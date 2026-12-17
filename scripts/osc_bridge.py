"""Forward a MIDI controller's knobs and faders to the app as OSC.

An example bridge (docs/main/ANIMATION.md, OSC input): each MIDI control
change becomes an OSC message `/midi/cc/<number>` with the value 0 to 1
(or 0 to 127 with --raw: set the OSC source's input range to match), sent
over UDP to the app's port. Pick the address in a signal track's OSC
source, or press Learn and move the knob.

Requirements: pip install mido python-rtmidi

    python scripts/osc_bridge.py --list            # the MIDI inputs
    python scripts/osc_bridge.py                   # the first input, to 127.0.0.1:9000
    python scripts/osc_bridge.py --input "nanoKONTROL2" --to 127.0.0.1:9000
"""

import argparse
import socket
import struct
import sys


def osc_string(s):
    b = s.encode("ascii") + b"\0"
    return b + b"\0" * (-len(b) % 4)


def osc_message(address, value):
    """One message, its one argument a float32."""
    return osc_string(address) + osc_string(",f") + struct.pack(">f", value)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--list", action="store_true", help="list the MIDI inputs and stop")
    p.add_argument("--input", help="the MIDI input's name (default: the first)")
    p.add_argument("--to", default="127.0.0.1:9000", metavar="HOST:PORT", help="where the app listens")
    p.add_argument("--raw", action="store_true", help="send 0 to 127, not 0 to 1")
    args = p.parse_args()

    try:
        import mido
    except ImportError:
        sys.exit("This bridge needs mido and a backend: pip install mido python-rtmidi")

    names = mido.get_input_names()
    if args.list:
        print("\n".join(names) or "No MIDI inputs.")
        return
    if not names:
        sys.exit("No MIDI inputs.")
    name = args.input or names[0]
    host, port = args.to.rsplit(":", 1)
    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    with mido.open_input(name) as midi:
        print(f"{midi.name} -> udp://{host}:{port} (Ctrl+C stops)")
        try:
            for msg in midi:
                if msg.type != "control_change":
                    continue
                address = f"/midi/cc/{msg.control}"
                value = float(msg.value) if args.raw else msg.value / 127.0
                sock.sendto(osc_message(address, value), (host, int(port)))
                print(f"{address} = {value:.3f}")
        except KeyboardInterrupt:
            pass


if __name__ == "__main__":
    main()
