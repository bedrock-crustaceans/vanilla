import json
import os
import sys

OUTPUT_FILES = {"DUMP": "pools_raw.json", "RULES": "rules_raw.json", "PROCS": "procs_raw.json", "ALIAS": "aliases_raw.json"}


def parse_log(path):
    found = {}
    with open(path, encoding="utf-8", errors="replace") as handle:
        for line in handle:
            tag, _, body = line.partition(" ")
            if tag in OUTPUT_FILES and body.startswith(("{", "[")):
                found[tag] = json.loads(body)
    return found


def main():
    if len(sys.argv) != 3:
        sys.exit("usage: split_dump.py <log> <dump dir>")
    log_path, out_dir = sys.argv[1:]
    found = parse_log(log_path)
    os.makedirs(out_dir, exist_ok=True)
    for tag, name in OUTPUT_FILES.items():
        if tag not in found:
            print("missing", tag, "(run the matching dumper)")
            continue
        with open(os.path.join(out_dir, name), "w", encoding="utf-8", newline="\n") as handle:
            json.dump(found[tag], handle)
        print("wrote", name)


if __name__ == "__main__":
    main()
