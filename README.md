# <img src="frontend/public/icon.svg" alt="MonaDNS Logo" align="center" height="48"> MonaDNS

MonaDNS is a transparent DNS-based traffic steering tool and resolver. It intercepts DNS queries for configured domains, responds with "Fake IPs", and automatically manages Linux networking rules (`nftables` and `iproute2`) to steer traffic destined to these fake IPs into specific network interfaces and routing tables. 

This functionality provides a lightweight, transparent proxying mechanism akin to the fake-ip features found in tools like Clash or Surge, designed to run directly on Linux routers or gateways.

## Features

- **Fake IP DNS Resolution**: Intercepts DNS requests for specified domains and returns dynamically allocated IPv4 and IPv6 addresses from a configured subnet.
- **Multi-Interface Traffic Steering**: Automatically maintains `nftables` chains and `ip rules` to mark and route traffic destined to the allocated Fake IPs through multiple designated interfaces and routing tables.
- **IP-based Steering**: Beyond DNS-based steering, MonaDNS can also steer traffic based on destination IP subnets.
- **Interface Health Checks**: Periodically pings one or more configured IPv4/IPv6 hosts per interface, measuring latency and packet loss.
- **High Availability Failover**: Automatically switches policies away from unhealthy interfaces using a global or per-interface fallback order, then switches back after a configurable recovery delay.
- **Automated NAT/Masquerade**: Optionally applies SNAT or Masquerade to the steered traffic per interface.
- **TCP MSS Clamping**: Built-in support for MSS clamping to prevent fragmentation issues on tunnel interfaces (e.g., WireGuard).
- **Upstream DNS Support**: Resolves non-intercepted domains via standard upstream resolvers including Quad9, Cloudflare, Google, or custom servers via UDP, DNS-over-TLS (DoT), or DNS-over-HTTPS (DoH).
- **Domain & IP Lists Management**: Supports adding individual domains/subnets or syncing lists from external sources.
- **GeoSite & GeoIP Support**: Integrated support for V2Ray-compatible `geosite.dat` and `geoip.dat` files for bulk domain and IP management.
- **Virtual Geo Protocols**: Reference geo categories directly in your lists using `geosite://<category>` or `geoip://<category>` (e.g., `geosite://google`, `geoip://cn`).
- **Integrated Web Interface**: A modern web UI built with Svelte 5 and TailwindCSS for managing configuration, domains, IPs, and lists.
- **REST API**: Fully documented OpenAPI (Swagger) endpoints for programmatic management.
- **Prometheus Metrics**: Built-in Prometheus exporter for monitoring DNS query metrics, traffic statistics, and interface health.

## Use Cases

- **Direct Router Installation**: Install MonaDNS directly on a Linux-based router (e.g., OpenWrt) to provide transparent steering for all connected clients.
- **Sidecar Gateway**: Run MonaDNS on a separate device (like a Raspberry Pi) in your network. Set the Fake IP subnets (`198.18.0.0/15` and `fd32:bfcc:fba0:1337::/64` by default) as static routes on your main router pointing to the MonaDNS device. Clients using MonaDNS as their DNS server will have their traffic automatically routed through it for configured domains.
- **VPN Server Smart Routing**: Deploy MonaDNS on a VPN server (WireGuard, OpenVPN). By pushing MonaDNS as the DNS server to VPN clients, you can steer specific client traffic through different exit nodes or local interfaces based on the requested domain or destination IP.

> [!IMPORTANT]
> If you deploy MonaDNS as a sidecar gateway, make sure the return path is symmetric.
> If the sidecar and clients are on the same L2 network or subnet, Linux may send reply packets directly back to the client instead of through the main router.
> That bypasses the router's stateful path, so conntrack/NAT on the router may not see the return traffic for established flows. The result is asymmetric routing: short connections may appear to work, but long-lived TCP sessions can stall, be reset, or stop working after the router's state expires.
> In practice, ensure that both directions of the flow traverse the same gateway, or use SNAT/masquerade/policy routing so replies are forced back through the router that owns the connection state.

## Architecture

The project is structured into two main components:

### Backend (`resolver/`)
A high-performance Rust application built with `hickory-dns` (for DNS handling), `axum` (for the HTTP API), and `nftables` / `rtnetlink` (for Linux network management).
- Serves as the primary DNS server.
- Manages multiple egress interfaces using `fwmark` and custom routing tables.
- Embeds and serves the pre-built Svelte frontend.
- Stores state and rules in an SQLite database.
- Modifies Linux networking state (requires appropriate capabilities, e.g., `CAP_NET_ADMIN` or `root`).

### Frontend (`frontend/`)
A Single Page Application (SPA) built with Svelte 5 and Vite. It interacts with the backend REST API to allow users to manage the DNS rules, IP rules, subscriptions, and core network configurations.

## Requirements

- **Linux OS**: MonaDNS heavily relies on Linux-specific networking APIs (`nftables` and `rtnetlink`).
- **Root Privileges / Capabilities**: Running the backend requires root access or `CAP_NET_ADMIN` to manipulate network interfaces, routing tables, and firewall rules. Health checks also require ICMP support, usually `CAP_NET_RAW`; `ping -m <fwmark>` additionally needs `CAP_NET_ADMIN`.
- **Routing Tables**: For each interface you want to steer traffic through, you must ensure a default route exists in the corresponding routing table.
  For example, if you use interface `wg0` with table `100`:
  ```bash
  sudo ip route add default dev wg0 table 100
  ```
  If you use `wg-quick`, you can set `Table = 100` in your Wireguard configuration to add the route automatically.

- **System Settings**:
  ```bash
  sudo sysctl -w net.ipv4.conf.all.rp_filter=0 # Disable reverse path filtering
  sudo sysctl -w net.ipv4.ip_forward=1 # Enable forwarding
  ```

## Configuration

MonaDNS can be configured via environment variables and a TOML configuration file.

### Environment Variables

| Variable               | Description                                                   | Default                    |
|:-----------------------|:--------------------------------------------------------------|:---------------------------|
| `MONADNS_CONFIG_PATH`  | Path to the TOML configuration file                           | `/opt/monadns/config.toml` |
| `MONADNS_DB_PATH`      | Path to the SQLite database                                   | `/opt/monadns/db.sqlite`   |
| `MONADNS_DNS_BIND`     | Address and port to bind the DNS server                       | `[::]:5553`                |
| `MONADNS_HTTP_BIND`    | Address and port to bind the HTTP API / UI                    | `[::1]:8080`                |
| `MONADNS_METRICS_BIND` | Optional address to bind the Prometheus exporter              | *(Disabled)*               |
| `MONADNS_API_PASSWORD` | Optional password for configuration (uses `X-Api-Key` header) | *(Disabled, no password)*  |
| `MONADNS_DNS_PROBE_ZONE` | Optional zone for uncached upstream probes | *(Disabled)* |

The management listener defaults to IPv6 loopback. Use `MONADNS_HTTP_BIND=127.0.0.1:8080` for IPv4 loopback. For remote administration, explicitly set a trusted bind address, set `MONADNS_API_PASSWORD`, and protect the connection with TLS. Metrics and public exports are independent of API authentication.

### Configuration File (`config.toml`)

The configuration file defines the network interfaces, subnets for Fake IPs, and upstream DNS resolvers.
Edit settings in the Web UI. To change either fake subnet, stop the service, edit the TOML file and restart it. Reassign explicit policies before renaming or deleting an interface. The resolver reserves routing rule priority 100 with protocol 197 and the nftables table `inet monadns_steering`. Configure each routing table separately and reserve the configured marks for MonaDNS. If a table loses its route, a marked connection cannot fall through to a different outbound interface.

On upgrade, back up SQLite and the configuration first. The migration preserves policy IDs and normalizes domains. For duplicates differing only by case or whitespace, the latest row ID wins and the other rows remain available in `legacy_domain_conflicts`. New installations use masquerading by default. Existing explicit SNAT addresses are retained.

```toml
default_interface = "wg0"
dns_routing_mode = "system"
ipv4_subnet = "198.18.0.0/15"
ipv6_subnet = "fd32:bfcc:fba0:1337::/64"
export_enabled = false
health_check_interval_seconds = 15
health_check_timeout_seconds = 12
health_check_ping_count = 5
failover_recovery_delay_seconds = 60
failover_interfaces = ["wg0", "eth0"]

[[interfaces]]
name = "wg0"
fwmark = 1
table_id = 100
tcp_mss_clamp = 1280
# ipv4_snat = "10.10.10.4"  # Optional address assigned to this interface
health_check_enabled = true
health_check_hosts = ["1.1.1.1", "2606:4700:4700::1111"]
health_check_latency_threshold_ms = 500
health_check_packet_loss_threshold_percent = 50
failover_mode = "global"
failover_interfaces = []

[[interfaces]]
name = "eth0"
fwmark = 2
table_id = 101
health_check_enabled = true
health_check_hosts = ["8.8.8.8", "2001:4860:4860::8888"]
health_check_latency_threshold_ms = 500
health_check_packet_loss_threshold_percent = 50
failover_mode = "disabled"
failover_interfaces = []

[upstream_resolver]
type = "Quad9Https"
```

Each enabled interface/host pair is checked using the global interval, timeout,
and ping count. Probes use `ping -n -m <fwmark> -I <interface>` so the check follows the same fwmark-based routing model as steered traffic.

By default every host must pass. Set `health_check_any_host = true` to accept one successful host. Missing and stale results do not qualify an interface as a healthy backup. An empty custom order disables alternatives for that interface.

Health is evaluated per host.

- `health_check_latency_threshold_ms`: average latency above this marks the check unhealthy.
- `health_check_packet_loss_threshold_percent`: packet loss above this marks the check unhealthy.
- unreachable/no-route ping results are treated as unhealthy with 100% packet loss.

Prometheus exposes these health metrics, labelled by `interface` and `host`:

- `interface_healthy`
- `interface_latency_milliseconds`
- `interface_packet_loss_percent`
- `interface_health_checks_total`
- `interface_health_check_failures_total`

#### High Availability Failover

Failover is runtime-only: MonaDNS does not rewrite saved rule/list configuration. Instead, rules, lists, fake-IP mappings, and subnet mappings keep their stable policy IDs while MonaDNS updates the policy-to-fwmark mapping used by `nftables`.

Global failover uses `failover_interfaces` as a preference order. For example:

```toml
failover_interfaces = ["warp1", "warp0", "eth0"]
```

If a rule normally uses `warp0` and `warp0` becomes unhealthy, MonaDNS picks the first healthy interface in that list, which would be `warp1` if it is healthy. When `warp0` becomes healthy again, MonaDNS switches back only after it has stayed healthy for `failover_recovery_delay_seconds`.

Per interface:

- `failover_mode = "global"` uses the global preference order.
- `failover_mode = "disabled"` keeps traffic on that interface even when it is unhealthy.
- `failover_mode = "custom"` uses that interface's `failover_interfaces` list instead of the global list.

If no fallback candidate is healthy, traffic stays on the originally selected interface. Interfaces with health checks disabled are treated as usable.

Established connections keep their original conntrack mark across policy changes to preserve the source NAT binding. New connections use the current effective interface. When the original path is unavailable, clients may need to reconnect. MonaDNS does not flush host conntrack state.

#### Upstream DNS routing

Choose **Upstream DNS routing** in General settings or set the top-level `dns_routing_mode` in TOML.

- `system` keeps the existing shared resolver and lets Linux route queries. This is the default when the setting is omitted. Use it for loopback nameservers.
- `default_interface` sends all upstream lookups through the effective default interface.
- `follow_policy` uses the effective interface of the matching domain rule, domain list or GeoSite entry. Unmatched names use the effective default. IP rules cannot select the DNS path before resolution.

Both interface modes apply failover and keep separate caches and connections per interface. Each selected device must reach the configured nameservers. MonaDNS marks and binds UDP, TCP, DoT and DoH sockets to that device. If the path is unavailable, the lookup can return SERVFAIL. The rule tester shows the selected DNS path without making a query. Client-side DNS caches and established connections can outlive a policy change.

#### DNS deadlines and monitoring

Each lookup has an eight-second resolution budget. The upstream gets up to two three-second attempts. A timeout can trigger one shared resolver replacement. Configure `MONADNS_DNS_PROBE_ZONE` with a zone you control to query a unique name every 30 seconds. A valid answer, NODATA or NXDOMAIN indicates a responsive upstream. Monitor `dns_probe_healthy`, `dns_probe_seconds`, `dns_upstream_timeouts`, `dns_retries`, `dns_resolver_resets` and `nft_update_failures`.

Fake address TTLs are capped at 60 seconds. SQLite stores renewable 120-second leases across restarts. Each family uses at most one million entries and returns SERVFAIL if all usable addresses are leased. The `mapped_ip_count` gauge tracks installed mappings. Traffic counters measure original-direction marked packets and conntrack replies inside the tunnel. Interface link counters can also include unrelated traffic and encapsulation.

#### Upstream Resolver Types
- `Quad9Https`, `CloudflareHttps`, `GoogleHttps`
- `Custom`:
  ```toml
  [upstream_resolver]
  type = "Custom"
  nameservers = [
    { addr = "1.1.1.1", protocol = "Plain" },
    { addr = "8.8.8.8", protocol = "Tls", tls_dns_name = "dns.google" }
  ]
  ```

## GeoSite & GeoIP Management

MonaDNS supports the widely used `geosite.dat` and `geoip.dat` binary formats for efficient management of large domain and IP lists.

1.  **Add Geo Sources:** In the "Geo Sources" tab, add URLs to your `.dat` files (e.g., from [v2fly/domain-list-community](https://github.com/v2fly/domain-list-community/releases/latest/download/dlc.dat) or [v2fly/geoip](https://github.com/v2fly/geoip/releases/latest/download/geoip.dat)).
2.  **Use Categories:** Once synced, you can use categories from these files in your Domain or IP lists using the following formats:
    *   `geosite://google` - All domains in the Google category.
    *   `geosite://cn` - All domains associated with China.
    *   `geoip://ir` - All IP subnets for Iran.
3.  **Efficiency:** MonaDNS decodes these files once and stores them in its database. Matching against these lists is highly optimized using a domain specificity fast-path.

> [!NOTE]
> Regex rules are not supported yet.

Feed downloads must return HTTP 200 within 60 seconds, contain valid entries and fit within 64 MiB. Text feeds use one ASCII domain (including punycode) or IP/CIDR per line. Blank lines and lines beginning with `#` are ignored. Manual sync waits for completion. An initial download error leaves the source configured for retry. A failed refresh retains the last valid data. Changing the source URL clears its previous entries.

## Dashboard and policy controls

The dashboard refreshes every five seconds while visible. Traffic totals and average DNS resolution time cover the current resolver process. The chart keeps ten minutes of ten-second aggregates in memory without recording query names or client addresses. Failures count SERVFAIL responses. These metrics work with the Prometheus exporter disabled.

- Use the **Enabled** switch on individual domain and IP rules to pause matching without deleting the rule. Existing rules remain enabled after migration. Disabled rules are skipped in exports and matching, so another rule or list can still match.
- Drag domain or IP lists by the grip, or use the up and down buttons. Clear the search filter to reorder. Earlier lists have priority.
- Enter a domain, IPv4 address or IPv6 address in **Rule tester** to preview a policy, matching pattern, source and effective route. The tester evaluates domain and subnet policies separately, without sending DNS queries or changing hit counters. It does not inspect existing fake-IP leases or conntrack state.
- IP routing updates may take a few seconds. Existing connections keep their original marks and cached DNS answers can outlive a policy change.

The management API exposes the dashboard at `GET /api/dashboard` and accepts a JSON body such as `{"value":"example.org"}` at `POST /api/rules/test`. A successful test returns a decision or JSON `null` for no match. Rule writes accept an optional boolean `enabled`. Omitting it preserves the state on updates and enables new rules.

## API & Documentation

When running, the application exposes a Swagger UI for exploring and testing the REST API. You can access it by navigating to:
`http://<MONADNS_HTTP_BIND>/swagger`

## Docker Support

MonaDNS can be run as a Docker container. Since it needs to manage the host's networking stack (`nftables`, routing tables), it requires elevated privileges and usually runs in host network mode.

### Docker Compose

The easiest way to run MonaDNS is using [Docker Compose](docker-compose.yaml).

### Building the Image

To build the Docker image locally:

```bash
docker build -t monadns .
```

The Dockerfile uses a multi-stage build to compile both the Svelte frontend and the Rust backend, resulting in a lean final image based on Debian.

## Development

### Frontend
```bash
cd frontend
pnpm install
pnpm dev
```

### Backend
```bash
cd resolver
cargo run
```
*(Note: Running the backend typically requires root privileges due to its interaction with `nftables`)*

## Building

> [!NOTE]
> Make sure to build the frontend first, so it gets embedded into the resolver binary.

```bash
cd frontend
pnpm build
```

```bash
cd resolver
cargo build
```

## Regression checks

Build the frontend first. From the repository root run `cargo test --locked --workspace`, `cargo clippy --locked --workspace --all-targets -- -D warnings` and `cargo fmt --all -- --check`.

For the Linux integration test run `cargo build --locked` and `python3 tests/network.py`. It creates isolated user and network namespaces and needs unprivileged user namespaces, nftables, iproute2, util-linux, iputils ping and dig. It exercises IPv4 and IPv6 traffic, policy switches, probe failures, DNS timeouts, rollback, persistence and cleanup.
