"""Linux network regression test. Run with python3 tests/network.py after cargo build."""

import atexit
import json
import os
import socket
import subprocess as sp
import sys
import tempfile
import threading
import time
import urllib.request
import urllib.error
from pathlib import Path

# Enter a private user + network namespace before creating any links or rules.
if len(sys.argv) == 1:
    with tempfile.TemporaryDirectory() as work:
        binary = (
            Path(
                os.environ.get(
                    "CARGO_TARGET_DIR", Path(__file__).resolve().parents[1] / "target"
                )
            ).resolve()
            / "debug"
            / "resolver"
        )
        sp.run(
            [
                "unshare",
                "-Urn",
                sys.executable,
                str(Path(__file__).resolve()),
                str(os.readlink("/proc/self/ns/net")),
            ],
            cwd=work,
            env=dict(os.environ, binary=str(binary)),
            check=True,
        )
    sys.exit()
if (
    sys.argv[1] == os.readlink("/proc/self/ns/net")
    or socket.if_nameindex() != [(1, "lo")]
    or "binary" not in os.environ
):
    raise RuntimeError("Refusing to run outside a private network namespace")
os.environ.pop("MONADNS_API_PASSWORD", None)
os.environ.pop("MONADNS_METRICS_BIND", None)


def run(*a):
    return sp.check_output(a, text=True)


run("ip", "link", "set", "lo", "up")

peers = []


@atexit.register
def cleanup():
    for p in peers:
        p.terminate()
        p.wait()


for i in range(2):
    iface = f"wg{i}"
    p = sp.Popen(["unshare", "-n", "sleep", "120"])
    peers.append(p)
    time.sleep(0.1)

    def remote(*a):
        return run("nsenter", "-t", str(p.pid), "-n", "ip", *a)

    run(
        "ip",
        "link",
        "add",
        iface,
        "type",
        "veth",
        "peer",
        "name",
        "peer",
        "netns",
        str(p.pid),
    )
    run("ip", "link", "set", iface, "up")
    run("ip", "addr", "add", f"10.0.{i}.1/24", "dev", iface)
    run("ip", "addr", "add", f"fd00:{i}::1/64", "dev", iface, "nodad")
    remote("link", "set", "lo", "up")
    remote("link", "set", "peer", "up")
    remote("addr", "add", f"10.0.{i}.2/24", "dev", "peer")
    remote("addr", "add", "192.0.2.1/32", "dev", "lo")
    remote("addr", "add", "203.0.113.53/32", "dev", "lo")
    remote("addr", "add", f"fd00:{i}::2/64", "dev", "peer", "nodad")
    remote("addr", "add", "2001:db8::1/128", "dev", "lo", "nodad")
    run(
        "ip",
        "-6",
        "route",
        "add",
        "default",
        "via",
        f"fd00:{i}::2",
        "dev",
        iface,
        "table",
        str(100 + i),
    )
    run(
        "ip",
        "route",
        "add",
        "default",
        "via",
        f"10.0.{i}.2",
        "dev",
        iface,
        "table",
        str(100 + i),
    )
    peer = sp.Popen(
        [
            "nsenter",
            "-t",
            str(p.pid),
            "-n",
            sys.executable,
            str(Path(__file__).with_name("network_peer.py")),
            str(i),
        ]
    )
    peers.append(peer)
run("ip", "route", "add", "default", "via", "10.0.0.2", "dev", "wg0")


run("ip", "-6", "route", "add", "default", "via", "fd00:0::2", "dev", "wg0")


def flow(sock, expected):
    sock.settimeout(2)
    v6 = sock.family == socket.AF_INET6
    sock.sendto(b"hello", ("fd32:bfcc:fba0:1337::1" if v6 else "198.18.0.1", 4545))
    observed = sock.recv(1024).decode()
    print(observed)
    source = (
        socket.inet_ntop(
            socket.AF_INET6, socket.inet_pton(socket.AF_INET6, f"fd00:{expected}::1")
        )
        if v6
        else f"10.0.{expected}.1"
    )
    assert observed == f"{expected} {source}", observed


run("ip", "rule", "add", "fwmark", "1", "lookup", "100", "priority", "110")
sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
sock.bind(("127.0.0.1", 5355))


def dns():
    while True:
        d, addr = sock.recvfrom(4096)
        if b"timeout" in d:
            continue
        question = d[12 : d.index(b"\0", 12) + 5]
        if b"truncated" in d:
            sock.sendto(d[:2] + bytes.fromhex("83800001000000000000") + question, addr)
            continue
        if b"missing" in d:
            soa = (
                bytes.fromhex("c00c000600010000003c00160000")
                + bytes(16)
                + bytes.fromhex("0000003c")
            )
            sock.sendto(
                d[:2] + bytes.fromhex("81830001000000010000") + question + soa, addr
            )
            continue
        if b"failure" in d:
            sock.sendto(d[:2] + bytes.fromhex("81820001000000000000") + question, addr)
            continue
        sock.sendto(
            d[:2]
            + bytes.fromhex("81800001000100000000")
            + question
            + (
                bytes.fromhex("c00c001c00010000000a0010")
                + socket.inet_pton(socket.AF_INET6, "2001:db8::1")
                if question[-4:-2] == bytes.fromhex("001c")
                else bytes.fromhex("c00c000100010000000a0004c0000201")
            ),
            addr,
        )


def tcp_upstream():
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 5355))
        listener.listen()
        connection, _ = listener.accept()
        with connection:
            size = int.from_bytes(connection.recv(2, socket.MSG_WAITALL), "big")
            d = connection.recv(size, socket.MSG_WAITALL)
            question = d[12 : d.index(bytes(1), 12) + 5]
            data = (
                d[:2]
                + bytes.fromhex("81800001000100000000")
                + question
                + bytes.fromhex("c00c000100010000000a0004c0000209")
            )
            connection.sendall(len(data).to_bytes(2, "big") + data)


threading.Thread(target=tcp_upstream, daemon=True).start()
threading.Thread(target=dns, daemon=True).start()


def api(path, payload=None, method=None, status=200):
    r = urllib.request.Request(
        "http://127.0.0.1:8080/api/" + path,
        None if payload is None else json.dumps(payload).encode(),
        {"Content-Type": "application/json"},
        method=method,
    )
    try:
        res = urllib.request.urlopen(r, timeout=5)
    except urllib.error.HTTPError as e:
        res = e
    data = res.read()
    assert res.status == status, (res.status, data)
    return json.loads(data)


def dns_path(name, expected):
    result = run("dig", "@127.0.0.1", "-p", "5553", name, "TXT", "+tries=1", "+time=9")
    if expected is None:
        assert "status: SERVFAIL" in result, result
    else:
        assert f'"{expected}"' in result, result


def routed_dns(mode, protocol="Plain", addr="192.0.2.1:5355"):
    server = dict(protocol=protocol, addr=addr, tls_dns_name="dns.test")
    api("config", {
        "dns_routing_mode": mode,
        "upstream_resolver": dict(type="Custom", nameservers=[server]),
    }, "PATCH")


def subnet_map_handles():
    objects = json.loads(run("nft", "-ja", "list", "maps", "inet"))["nftables"]
    return {
        m["name"]: m["handle"]
        for obj in objects
        if (m := obj.get("map")) and m["table"] == "monadns_steering"
        and m["name"].startswith("subnet_to_policy_")
    }


def query(*args, kind="A"):
    return run(
        "dig",
        "@127.0.0.1",
        "-p",
        "5553",
        "example.org",
        kind,
        "+short",
        "+time=3",
        "+tries=1",
        *args,
    ).splitlines()[0]


os.environ.update(
    MONADNS_CONFIG_PATH=os.path.abspath("config"),
    MONADNS_DB_PATH=os.path.abspath("db"),
    MONADNS_HTTP_BIND="127.0.0.1:8080",
    MONADNS_DNS_BIND="127.0.0.1:5553",
)
for iteration in range(2):
    p = sp.Popen([os.environ["binary"]])
    try:
        for _ in range(100):
            if p.poll() is not None:
                raise RuntimeError("Resolver failed to start")
            try:
                api("config")
                break
            except urllib.error.URLError:
                time.sleep(0.05)
        with urllib.request.urlopen("http://127.0.0.1:8080/api-docs/openapi.json", timeout=5) as doc:
            assert api("version") == json.load(doc)["info"]["version"]
        settings = api("config")
        if not iteration:
            settings["interfaces"][0].update(health_check_enabled=False)
            settings["interfaces"].append(
                dict(settings["interfaces"][0], name="wg1", fwmark=2, table_id=101)
            )
            settings["upstream_resolver"] = {
                "type": "Custom",
                "nameservers": [{"protocol": "Plain", "addr": "127.0.0.1:5355"}],
            }
            api("config", settings, "PATCH")
            api("config", settings, "PATCH")
            api("config", {"interfaces": []}, "PATCH", 400)
            api("domains", {"domain": "Example.ORG", "include_subdomains": True})
            # Reusing a live interval map can misroute unrelated packets during
            # reload. Check kernel object identity without racing the update.
            previous = subnet_map_handles()
            assert set(previous) == {"subnet_to_policy_v4", "subnet_to_policy_v6"}
            api("ips", {"subnet": "192.0.2.1/24"})
            api("ips", {"subnet": "2001:db8:1234::/48"})
            api("ips", {"subnet": "bogus"}, status=400)
            api("ips", {"subnet": "198.18.0.0/15", "interface": "wg0"})
            api("config", {"export_enabled": True}, "PATCH")
            current = subnet_map_handles()
            assert all(current[name] != handle for name, handle in previous.items())
            for family, address in [(4, "192.0.2.0/24"), (6, "2001:db8:1234::/48")]:
                assert address in run(
                    "nft", "list", "map", "inet", "monadns_steering",
                    f"subnet_to_policy_v{family}",
                )
            before = api("dashboard")
            assert before["policies"]["domain_rules"] == 1
            hit = api("rules/test", {"value": "WWW.Example.org."})
            assert hit["dns_egress"] == "system"
            assert hit["pattern"] == "example.org" and hit["effective"] == "wg0"
            assert api("rules/test", {"value": "192.0.2.9"})["pattern"] == "192.0.2.0/24"
            assert api("rules/test", {"value": "unknown.org"}) is None
            api("rules/test", {"value": "https://invalid"}, status=400)
            assert api("dashboard")["traffic"]["totals"] == before["traffic"]["totals"]
            rule = api("domains")[0]
            api("domains", dict(rule, enabled=False))
            assert api("rules/test", {"value": "example.org"}) is None
            assert api("dashboard")["policies"]["domain_rules"] == 0
            assert query() == "192.0.2.1"
            api("domains", dict(rule, enabled=True))
            assert query() == "198.18.0.1"
            assert api("dashboard")["traffic"]["totals"]["intercepted"] >= 1
            assert (
                run(
                    "dig", "@127.0.0.1", "-p", "5553", "truncated.org", "A", "+short"
                ).strip()
                == "192.0.2.9"
            )
            negative = run("dig", "@127.0.0.1", "-p", "5553", "missing.org", "A")
            assert "status: NXDOMAIN" in negative and "SOA" in negative, negative
            with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as malformed:
                malformed.settimeout(2)
                malformed.sendto(
                    bytes.fromhex("123401000000000000000000"), ("127.0.0.1", 5553)
                )
                assert malformed.recv(512)[3] & 15 == 1
            first = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
            flow(first, 0)
            assert query(kind="AAAA") == "fd32:bfcc:fba0:1337::1"
            first6 = socket.socket(socket.AF_INET6, socket.SOCK_DGRAM)
            flow(first6, 0)
            api("config", {"default_interface": "wg1"}, "PATCH")
            flow(first, 0)
            flow(first6, 0)
            flow(socket.socket(socket.AF_INET6, socket.SOCK_DGRAM), 1)
            flow(socket.socket(socket.AF_INET, socket.SOCK_DGRAM), 1)
            counters = run("nft", "list", "counters")
            for direction in ["rx", "tx"]:
                for name, count in [("wg0", 2), ("wg1", 1)]:
                    assert (
                        f"packets {count} "
                        in counters.split(f"cnt_v4_{direction}_{name} {{")[1].split(
                            "}"
                        )[0]
                    ), counters
            for name in ("failure.org", "timeout.org"):
                result = run(
                    "dig", "@127.0.0.1", "-p", "5553", name, "A", "+time=10", "+tries=1"
                )
                assert "status: SERVFAIL" in result, result
            assert query() == "198.18.0.1"
            # Hold a TLS socket open without completing the handshake.
            with socket.socket() as stalled:
                stalled.bind(("127.0.0.1", 0))
                stalled.listen()
                api(
                    "config",
                    {
                        "upstream_resolver": {
                            "type": "Custom",
                            "nameservers": [
                                {
                                    "addr": f"127.0.0.1:{stalled.getsockname()[1]}",
                                    "protocol": "Https",
                                    "tls_dns_name": "dns.test",
                                }
                            ],
                        }
                    },
                    "PATCH",
                )
                assert "status: SERVFAIL" in run(
                    "dig",
                    "@127.0.0.1",
                    "-p",
                    "5553",
                    "uncached.org",
                    "A",
                    "+time=10",
                    "+tries=1",
                )
                api(
                    "config",
                    {"upstream_resolver": settings["upstream_resolver"]},
                    "PATCH",
                )
            assert query() == "198.18.0.1"
            # The same upstream IP lives behind both devices. A TXT answer identifies
            # the actual path without allocating a fake address.
            api("domains", dict(rule, interface="wg0"))
            routed_dns("default_interface")
            assert api("rules/test", {"value": "example.org"})["dns_egress"] == "wg1"
            dns_path("example.org", "wg1-udp")
            routed_dns("follow_policy")
            assert api("rules/test", {"value": "example.org"})["dns_egress"] == "wg0"
            dns_path("example.org", "wg0-udp")
            dns_path("unmatched.org", "wg1-udp")
            api("domains", dict(rule, interface="default"))
            dns_path("example.org", "wg1-udp")
            dns_path("truncated.example.org", "wg1-tcp")
            # Use an upstream outside the IP policies. Linux routes via wg0,
            # while the configured default for matching rules is wg1.
            routed_dns("follow_policy_or_system", addr="203.0.113.53:5355")
            assert api("dashboard")["default_dns_egress"] == "system"
            assert api("rules/test", {"value": "example.org"})["dns_egress"] == "wg1"
            dns_path("unmatched.org", "wg0-udp")
            dns_path("example.org", "wg1-udp")
            # A cached answer for the same name must stay on its original path.
            api("domains", dict(rule, interface="default", enabled=False))
            dns_path("example.org", "wg0-udp")
            api("domains", dict(rule, interface="wg1", enabled=True))
            dns_path("example.org", "wg1-udp")
            api("domains", dict(rule, interface="default", enabled=True))
            routed_dns("follow_policy", addr="[2001:db8::1]:5355")
            dns_path("example.org", "wg1-udp")
            for protocol in ("Tls", "Https"):
                Path("handshakes").write_text("")
                routed_dns("follow_policy", protocol)
                dns_path("encrypted.example.org", None)
                assert set(Path("handshakes").read_text().split()) == {"1"}, protocol
            routed_dns("follow_policy_or_system", addr="203.0.113.53:5355")
            # Losing a route must not leak the flow onto wg0 via the main table.
            pinned = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
            flow(pinned, 1)
            run("ip", "route", "del", "default", "table", "101")
            try:
                for client in (
                    pinned,
                    socket.socket(socket.AF_INET, socket.SOCK_DGRAM),
                ):
                    client.settimeout(0.3)
                    try:
                        client.sendto(b"blocked", ("198.18.0.1", 4545))
                        reply = client.recv(1024)
                    except OSError:
                        continue
                    raise AssertionError(("unexpected route fallback", reply))
            finally:
                run(
                    "ip",
                    "route",
                    "add",
                    "default",
                    "via",
                    "10.0.1.2",
                    "dev",
                    "wg1",
                    "table",
                    "101",
                )
            # Device binding can still reach a directly connected peer. Remove
            # its DNS address so only the wrong device can answer this query.
            peer_ip = ["nsenter", "-t", str(peers[2].pid), "-n", "ip", "addr"]
            run(*peer_ip, "del", "203.0.113.53/32", "dev", "lo")
            try:
                dns_path("reachable.org", "wg0-udp")
                dns_path("blocked.example.org", None)
            finally:
                run(*peer_ip, "add", "203.0.113.53/32", "dev", "lo")
            # Real ICMP probes fail and recover while the UDP service keeps responding.
            health = api("config")
            health["interfaces"][1].update(
                health_check_enabled=True, health_check_hosts=["10.0.1.2"]
            )
            health.update(
                health_check_ping_count=1,
                health_check_timeout_seconds=1,
                health_check_interval_seconds=1,
                failover_recovery_delay_seconds=2,
                failover_interfaces=["wg0"],
            )
            api("config", health, "PATCH")

            def wait_for_mark(mark):
                for _ in range(90):
                    mapping = run(
                        "nft",
                        "list",
                        "map",
                        "inet",
                        "monadns_steering",
                        "policy_to_mark",
                    )
                    if f"0x01000001 : 0x{mark:08x}" in mapping:
                        return
                    time.sleep(0.15)
                raise AssertionError((mapping, api("health/interfaces")))

            wait_for_mark(2)
            remote_nft = ["nsenter", "-t", str(peers[2].pid), "-n", "nft"]
            run(*remote_nft, "add", "table", "ip", "probe")
            run(
                *remote_nft,
                "add",
                "chain",
                "ip",
                "probe",
                "input",
                "{ type filter hook input priority 0; }",
            )
            run(
                *remote_nft,
                "add",
                "rule",
                "ip",
                "probe",
                "input",
                "icmp",
                "type",
                "echo-request",
                "drop",
            )
            wait_for_mark(1)
            dns_path("failover.example.org", "wg0-udp")
            flow(socket.socket(socket.AF_INET, socket.SOCK_DGRAM), 0)
            run(*remote_nft, "delete", "table", "ip", "probe")
            wait_for_mark(2)
            flow(socket.socket(socket.AF_INET, socket.SOCK_DGRAM), 1)
            dns_path("failover.example.org", "wg1-udp")
            api("config", {
                "dns_routing_mode": "system",
                "upstream_resolver": settings["upstream_resolver"],
            }, "PATCH")
            # Simulate failure after kernel updates, during config persistence.
            os.rename("config", "saved")
            os.mkdir("config")
            api("config", {"default_interface": "wg0"}, "PATCH", 500)
            os.rmdir("config")
            os.rename("saved", "config")
            assert api("config")["default_interface"] == "wg1"
            flow(socket.socket(socket.AF_INET, socket.SOCK_DGRAM), 1)

        assert query() == query("+tcp") == "198.18.0.1"
        print(run("nft", "list", "map", "inet", "monadns_steering", "policy_to_mark"))
        # Fail an nft update and ensure the uncommitted policy does not survive.
        if iteration:
            run("nft", "delete", "table", "inet", "monadns_steering")
            api(
                "domains",
                {"domain": "rollback.org", "include_subdomains": False},
                status=500,
            )
            assert [row["domain"] for row in api("domains")] == ["example.org"]
    finally:
        p.terminate()
        assert p.wait(timeout=5) == 0
    assert "110:" in run("ip", "rule") and "100:" not in run("ip", "rule")
    assert "monadns_steering" not in run("nft", "list", "tables")
