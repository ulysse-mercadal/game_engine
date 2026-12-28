"""Chooses the version of the packages, from the tags of the past ones.

Usage: version.py next <branch>|set <version>

`next` prints it, or nothing if the present commit already has its packages. `main` gets versions,
such as 0.2.0, and the other branches get their candidates: 0.2.0-rc.1, then 0.2.0-rc.2.

The version is the one of Cargo.toml until it is released. Then the minor number goes up by
itself, and writing a higher version in Cargo.toml chooses another one.

`set` writes a version in Cargo.toml and Cargo.lock, for the programs to know it.
"""

import pathlib
import re
import subprocess
import sys

MANIFEST = pathlib.Path("Cargo.toml")
LOCK = pathlib.Path("Cargo.lock")
WRITTEN = re.compile(r'(\[workspace\.package\]\nversion = ")([^"]+)(")')
TAG = re.compile(r"v(\d+)\.(\d+)\.(\d+)(?:-rc\.(\d+))?")


def tags(*options):
    """Returns the versions that have a tag, each with its candidate, or None if it is released."""
    command = ["git", "tag", "--list", *options]
    names = subprocess.run(command, check=True, capture_output=True, text=True).stdout.split()
    found = []
    for match in filter(None, map(TAG.fullmatch, names)):
        *version, candidate = match.groups()
        found.append((tuple(map(int, version)), candidate and int(candidate)))
    return found


def next_version(branch, written, past, here):
    """Returns the version to build, or None if there is nothing to do.

    `written` is the one of Cargo.toml, `past` every tag, and `here` those that contain the commit.
    """
    is_release = branch == "main"
    if any(candidate is None or not is_release for _, candidate in here):
        return None
    version = tuple(map(int, written.split(".")))
    released = max((version for version, candidate in past if candidate is None), default=None)
    if released and version <= released:
        version = (released[0], released[1] + 1, 0)
    name = ".".join(map(str, version))
    if is_release:
        return name
    candidates = [number for of, number in past if of == version and number is not None]
    return f"{name}-rc.{max(candidates, default=0) + 1}"


def set_version(version):
    """Writes the version of every crate of the workspace, which are those without a source."""
    manifest = MANIFEST.read_text(encoding="utf-8")
    MANIFEST.write_text(WRITTEN.sub(rf"\g<1>{version}\g<3>", manifest), encoding="utf-8")
    packages = LOCK.read_text(encoding="utf-8").split("\n\n")
    for index, package in enumerate(packages):
        if package.startswith("[[package]]") and "\nsource = " not in package:
            packages[index] = re.sub(r'(?m)^version = ".*"$', f'version = "{version}"', package)
    LOCK.write_text("\n\n".join(packages), encoding="utf-8")


if __name__ == "__main__":
    action, argument = sys.argv[1:]
    if action == "set":
        set_version(argument)
    else:
        written = WRITTEN.search(MANIFEST.read_text(encoding="utf-8")).group(2)
        print(next_version(argument, written, tags(), tags("--contains", "HEAD")) or "")
