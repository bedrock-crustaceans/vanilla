import json
import os
import struct
import subprocess
import sys
import threading

TOOLS_DIR = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MIN_POINTER = 0x10000
MAX_POINTER = 0x7FFFFFFFFFFF
MAX_STRING_LENGTH = 128


def bds_version():
    with open(os.path.join(os.path.dirname(TOOLS_DIR), "BDS_VERSION"), encoding="utf-8") as handle:
        return handle.read().strip()


def layout_file(variable, name):
    return os.environ.get(variable) or os.path.join(TOOLS_DIR, "layouts", bds_version(), name)


def load_layout(section):
    path = layout_file("BDS_LAYOUT", "layout.json")
    with open(path, encoding="utf-8") as handle:
        return json.load(handle)[section]


def is_pointer(value):
    return MIN_POINTER < value < MAX_POINTER


def write_properties(bds_dir, settings):
    path = os.path.join(bds_dir, "server.properties")
    with open(path, encoding="utf-8") as handle:
        lines = handle.read().splitlines()
    lines = [line for line in lines if line.split("=", 1)[0] not in settings]
    lines += [f"{key}={value}" for key, value in settings.items()]
    with open(path, "w", encoding="utf-8", newline="\n") as handle:
        handle.write("\n".join(lines) + "\n")


class Server:
    def __init__(self, bds_dir, level_name, seed, port):
        self.bds_dir = bds_dir
        self.settings = {
            "level-name": level_name,
            "level-seed": seed,
            "server-port": str(port),
            "server-portv6": str(port + 1),
            "online-mode": "false",
            "allow-list": "false",
            "enable-lan-visibility": "false",
        }
        self.log = []
        self.process = None

    @property
    def pid(self):
        return self.process.pid

    def start(self, timeout):
        write_properties(self.bds_dir, self.settings)
        self.process = subprocess.Popen(
            ["./bedrock_server"],
            cwd=self.bds_dir,
            env=dict(os.environ, LD_LIBRARY_PATH="."),
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
        )
        started = threading.Event()

        def pump():
            for line in self.process.stdout:
                self.log.append(line.rstrip())
                if "Server started" in line:
                    started.set()

        threading.Thread(target=pump, daemon=True).start()
        if not started.wait(timeout):
            self.process.kill()
            sys.exit("server did not start:\n" + "\n".join(self.log[-15:]))

    def send(self, command):
        self.process.stdin.write(command + "\n")
        self.process.stdin.flush()

    def stop(self):
        try:
            self.send("stop")
            self.process.wait(30)
        except Exception:
            self.process.kill()


class Memory:
    def __init__(self, pid):
        self.file = open(f"/proc/{pid}/mem", "rb", buffering=0)
        self.base = None
        self.regions = []
        with open(f"/proc/{pid}/maps") as maps:
            for line in maps:
                parts = line.split()
                low, high = (int(value, 16) for value in parts[0].split("-"))
                if self.base is None and parts[-1].endswith("bedrock_server"):
                    self.base = low
                if parts[1].startswith("rw") and high > low:
                    self.regions.append((low, high))

    def read(self, address, size):
        if not is_pointer(address):
            raise OSError("address out of range")
        self.file.seek(address)
        return self.file.read(size)

    def u64(self, address):
        return struct.unpack("<Q", self.read(address, 8))[0]

    def i64s(self, address, count):
        return struct.unpack(f"<{count}q", self.read(address, 8 * count))

    def chunks(self, size):
        for low, high in self.regions:
            address = low
            while address < high:
                length = min(size, high - address)
                try:
                    yield address, self.read(address, length)
                except OSError:
                    break
                address += length

    def scan(self, pattern, step=1 << 24):
        for low, high in self.regions:
            address = low
            while address < high:
                try:
                    block = self.read(address, min(step + len(pattern) - 1, high - address))
                except OSError:
                    break
                position = block.find(pattern)
                while 0 <= position < step:
                    yield address + position
                    position = block.find(pattern, position + 1)
                address += step

    def string(self, raw, offset):
        first = raw[offset]
        if first & 1:
            length, pointer = struct.unpack_from("<QQ", raw, offset + 8)
            if not 0 < length < MAX_STRING_LENGTH or not is_pointer(pointer):
                return None
            try:
                return self.read(pointer, length).decode("latin1")
            except OSError:
                return None
        length = first >> 1
        if not 0 < length <= 22:
            return None
        return raw[offset + 1 : offset + 1 + length].decode("latin1", "replace")
