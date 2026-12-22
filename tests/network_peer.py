"""Echo and DNS fixtures for one isolated peer in network.py."""

import select
import socket
import sys


def listener(address, port, kind=socket.SOCK_DGRAM):
    family = socket.AF_INET6 if ":" in address else socket.AF_INET
    sock = socket.socket(family, kind)
    sock.bind((address, port))
    if kind == socket.SOCK_STREAM:
        sock.listen()
    return sock


def txt_answer(query, label, transport):
    question = query[12 : query.index(b"\0", 12) + 5]
    if b"truncated" in query and transport == "udp":
        return query[:2] + bytes.fromhex("83800001000000000000") + question

    text = f"wg{label}-{transport}".encode()
    record = bytes([len(text)]) + text
    return (
        query[:2]
        + bytes.fromhex("81800001000100000000")
        + question
        + bytes.fromhex("c00c001000010000003c")
        + len(record).to_bytes(2, "big")
        + record
    )


def serve_tcp(server, label):
    conn, _ = server.accept()
    with conn:
        conn.settimeout(2)
        header = conn.recv(2, socket.MSG_WAITALL)
        if header == bytes.fromhex("1603"):
            # Record which peer received the TLS ClientHello, then abort the handshake.
            with open("handshakes", "a") as log:
                print(label, file=log)
        elif header:
            query = conn.recv(int.from_bytes(header, "big"), socket.MSG_WAITALL)
            reply = txt_answer(query, label, "tcp")
            conn.sendall(len(reply).to_bytes(2, "big") + reply)


def serve(label):
    addresses = ("192.0.2.1", "2001:db8::1")
    echo = [listener(addr, 4545) for addr in addresses]
    dns = [listener(addr, 5355) for addr in addresses]
    dns.append(listener("203.0.113.53", 5355))
    tcp = listener(addresses[0], 5355, socket.SOCK_STREAM)
    while True:
        for sock in select.select([*echo, *dns, tcp], [], [])[0]:
            if sock is tcp:
                serve_tcp(sock, label)
                continue
            data, addr = sock.recvfrom(4096)
            if sock in dns:
                reply = txt_answer(data, label, "udp")
            else:
                reply = f"{label} {addr[0]}".encode()
            sock.sendto(reply, addr)


if __name__ == "__main__":
    serve(sys.argv[1])
