"""mise pin agreement check. See mise-pins-check.sh.

`mise.toml` pins the tools a contributor installs with `mise install`. Each pin
must equal what CI installs, read from where CI reads it:

- `rust`: the `channel` of `rust-toolchain.toml`;
- `node`: every `node-version:` in `.github/workflows/*.yml`;
- `python`: every `python-version:` in the workflows;
- `github:wasm-bindgen/wasm-bindgen`: the `wasm-bindgen` package of
  `crates/cratestack-studio-ui/Cargo.lock` (Trunk matches it exactly);
- `github:rust-cross/cargo-zigbuild`: every `cargo-zigbuild@X` in the workflows;
- `github:trunk-rs/trunk`: the install-trunk-toolchain action must read it from
  `mise.toml`, so CI installs this pin by construction;
- `flutter` and `dart`: every `subosito/flutter-action` step must take
  `flutter-version` and every `dart-lang/setup-dart` step `sdk` from the
  `mise-pin` step before it, so CI installs these pins by construction.

Every tool above must be pinned, and every pin must be one of them: a new pin
needs a rule here, or it could drift unseen. A source that yields no version
fails the check rather than passing it vacuously.
Needs Python 3.11 or later (`tomllib`).
"""

import glob
import re
import sys
import tomllib

TRUNK = "github:trunk-rs/trunk"
TRUNK_ACTION = ".github/actions/install-trunk-toolchain/action.yml"

# A setup action, the input that must carry the pin, and the pin's tool.
READ_FROM_MISE = (
    ("subosito/flutter-action", "flutter-version", "flutter"),
    ("dart-lang/setup-dart", "sdk", "dart"),
)


def setup_steps_off_the_pin():
    """Every use of a READ_FROM_MISE action whose `with:` block does not take
    its version from the `mise-pin` step, as `path:line action`."""
    bad = []
    for path in sorted(glob.glob(".github/workflows/*.yml")):
        with open(path, encoding="utf-8") as f:
            lines = f.read().split("\n")
        for number, line in enumerate(lines):
            for action, key, tool in READ_FROM_MISE:
                if not re.match(rf"\s*(- )?uses: {re.escape(action)}@", line):
                    continue
                # The step's own lines: deeper than the `uses:` key itself.
                indent = len(line) - len(line.lstrip(" -"))
                block = []
                for following in lines[number + 1 :]:
                    if following.strip() and len(following) - len(following.lstrip()) < indent:
                        break
                    block.append(following.strip())
                want = f"{key}: ${{{{ steps.{tool}-pin.outputs.version }}}}"
                if want not in block:
                    bad.append(f"{path}:{number + 1} {action}")
    return bad


def workflow_values(pattern):
    found = set()
    for path in sorted(glob.glob(".github/workflows/*.yml")):
        with open(path, encoding="utf-8") as f:
            for line in f:
                if line.lstrip().startswith("#"):
                    continue
                found.update(m.group(1) for m in re.finditer(pattern, line))
    return found


def lockfile_version(path, name):
    with open(path, "rb") as f:
        lock = tomllib.load(f)
    return {p["version"] for p in lock.get("package", []) if p["name"] == name}


def main():
    with open("mise.toml", "rb") as f:
        pins = tomllib.load(f).get("tools", {})
    with open("rust-toolchain.toml", "rb") as f:
        channel = tomllib.load(f)["toolchain"]["channel"]

    expected = {
        "rust": {channel},
        "node": workflow_values(r"node-version:\s*[\"']?([\w.]+)"),
        "python": workflow_values(r"python-version:\s*[\"']?([\w.]+)"),
        "github:wasm-bindgen/wasm-bindgen": lockfile_version(
            "crates/cratestack-studio-ui/Cargo.lock", "wasm-bindgen"
        ),
        "github:rust-cross/cargo-zigbuild": workflow_values(r"cargo-zigbuild@([\w.]+)"),
    }

    errors = []
    for tool, versions in expected.items():
        pin = pins.get(tool)
        if not versions:
            errors.append(f"{tool}: found no version in CI to compare with")
        elif len(versions) > 1:
            errors.append(f"{tool}: CI itself uses several versions {sorted(versions)}")
        elif pin is None:
            errors.append(f"{tool}: CI uses {versions.pop()}, mise.toml has no pin")
        elif str(pin) not in versions:
            errors.append(f"{tool}: mise.toml pins {pin}, CI uses {versions.pop()}")

    if TRUNK not in pins:
        errors.append(f"{TRUNK}: mise.toml has no pin; the Trunk action reads it")
    with open(TRUNK_ACTION, encoding="utf-8") as f:
        if "mise.toml" not in f.read():
            errors.append(f"{TRUNK_ACTION} no longer reads trunk's version from mise.toml")

    for _, _, tool in READ_FROM_MISE:
        if tool not in pins:
            errors.append(f"{tool}: mise.toml has no pin; CI's setup steps read it")
    for where in setup_steps_off_the_pin():
        errors.append(f"{where}: does not install the mise.toml pin (use the mise-pin step)")

    read_from_mise = {TRUNK} | {tool for _, _, tool in READ_FROM_MISE}
    for tool in pins:
        if tool not in expected and tool not in read_from_mise:
            errors.append(f"{tool}: pinned in mise.toml but no rule compares it with CI")

    for error in errors:
        print(f"mise-pins: {error}", file=sys.stderr)
    if errors:
        return 1
    print(f"mise-pins: {len(pins)} pins agree with CI")
    return 0


if __name__ == "__main__":
    sys.exit(main())
