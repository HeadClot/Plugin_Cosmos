"""Adds Cosmos to the engine's workspace, for CI.

Its crates name each other by path, so Cargo finds them all from the root crate:
one line in `members` is enough. Run from the engine's root, with Cosmos checked
out at plugins/vendor/cosmos. Does nothing if the line is already there.
"""

from pathlib import Path

LINE = '    "plugins/vendor/cosmos",\n'
START = "\nmembers = [\n"


def main():
    manifest = Path("Cargo.toml")
    text = manifest.read_text(encoding="utf-8")
    if LINE in text:
        print("The engine already lists Cosmos.")
        return
    if text.count(START) != 1:
        raise SystemExit("expected one 'members = [' line in the engine's Cargo.toml")
    text = text.replace(START, START + LINE)
    manifest.write_text(text, encoding="utf-8", newline="\n")
    print("Added Cosmos to the engine's workspace.")


if __name__ == "__main__":
    main()
