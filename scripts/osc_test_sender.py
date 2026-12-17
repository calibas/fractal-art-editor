"""Send test OSC signals to the app, over UDP or as a WebSocket server.

For trying a signal track's OSC source (docs/main/ANIMATION.md, OSC input)
without a controller. Python's standard library only.

    python scripts/osc_test_sender.py                 # UDP to 127.0.0.1:9000
    python scripts/osc_test_sender.py --udp 192.168.1.20:9000
    python scripts/osc_test_sender.py --ws 8080       # a server at ws://localhost:8080

With --ws the app (desktop or web) is the client: turn WebSocket on in the
OSC source with the address ws://localhost:8080. Each frame is one OSC
packet, binary.

Addresses sent, 30 times a second:
    /test/sine   0 to 1, a sine of 4 seconds
    /test/saw    0 to 1, a ramp of 2 seconds
    /test/cc     0 to 127, a ramp of 8 seconds (to try the input range)
"""

import argparse
import base64
import hashlib
import math
import socket
import struct
import threading
import time

RATE = 30.0


def osc_string(s):
    b = s.encode("ascii") + b"\0"
    return b + b"\0" * (-len(b) % 4)


def osc_message(address, value):
    """One message, its one argument a float32."""
    return osc_string(address) + osc_string(",f") + struct.pack(">f", value)


def values(t):
    return [
        ("/test/sine", 0.5 + 0.5 * math.sin(2 * math.pi * t / 4.0)),
        ("/test/saw", (t / 2.0) % 1.0),
        ("/test/cc", float(int(127 * ((t / 8.0) % 1.0)))),
    ]


def run_udp(target):
    host, port = target.rsplit(":", 1)
    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    print(f"Sending to udp://{host}:{port} (Ctrl+C stops)")
    start = time.time()
    while True:
        t = time.time() - start
        for address, v in values(t):
            sock.sendto(osc_message(address, v), (host, int(port)))
        time.sleep(1.0 / RATE)


# RFC 6455's GUID; `ws_accept` checks it against the RFC's worked example.
WS_GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"


def ws_accept(key):
    return base64.b64encode(hashlib.sha1((key + WS_GUID).encode()).digest()).decode()


assert ws_accept("dGhlIHNhbXBsZSBub25jZQ==") == "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="


def ws_frame(payload):
    """A binary frame, unmasked (a server's)."""
    n = len(payload)
    if n < 126:
        head = struct.pack(">BB", 0x82, n)
    elif n < 65536:
        head = struct.pack(">BBH", 0x82, 126, n)
    else:
        head = struct.pack(">BBQ", 0x82, 127, n)
    return head + payload


def serve_client(conn, addr):
    try:
        request = b""
        while b"\r\n\r\n" not in request:
            chunk = conn.recv(4096)
            if not chunk:
                return
            request += chunk
        key = None
        for line in request.decode("latin-1").split("\r\n"):
            if line.lower().startswith("sec-websocket-key:"):
                key = line.split(":", 1)[1].strip()
        if key is None:
            conn.sendall(b"HTTP/1.1 400 Bad Request\r\n\r\n")
            return
        accept = ws_accept(key)
        conn.sendall(
            "HTTP/1.1 101 Switching Protocols\r\n"
            "Upgrade: websocket\r\nConnection: Upgrade\r\n"
            f"Sec-WebSocket-Accept: {accept}\r\n\r\n".encode()
        )
        print(f"Client {addr[0]}:{addr[1]} connected")
        start = time.time()
        while True:
            t = time.time() - start
            for address, v in values(t):
                conn.sendall(ws_frame(osc_message(address, v)))
            time.sleep(1.0 / RATE)
    except OSError:
        pass
    finally:
        print(f"Client {addr[0]}:{addr[1]} gone")
        conn.close()


def run_ws(port):
    server = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    server.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    server.bind(("127.0.0.1", port))
    server.listen()
    print(f"WebSocket server at ws://localhost:{port} (Ctrl+C stops)")
    while True:
        conn, addr = server.accept()
        threading.Thread(target=serve_client, args=(conn, addr), daemon=True).start()


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    g = p.add_mutually_exclusive_group()
    g.add_argument("--udp", metavar="HOST:PORT", default="127.0.0.1:9000", help="send over UDP (the default)")
    g.add_argument("--ws", metavar="PORT", type=int, help="serve a WebSocket on this port instead")
    args = p.parse_args()
    try:
        if args.ws:
            run_ws(args.ws)
        else:
            run_udp(args.udp)
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
