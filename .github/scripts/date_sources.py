"""Lets Cargo reuse a build that comes from the cache.

Cargo compiles a crate again when one of its files is newer than the last build, and a checkout
makes every file new. So the build is cached with the list of the files it was made from. The
files that are still the same get an old date, and the others get the present one: the build may
have been saved after the checkout.

Usage: date_sources.py restore|record <list>

`record` writes the list. Only do it once everything is built: a crate that failed to build
would look up to date in the next run.
"""

import os
import pathlib
import subprocess
import sys

# 1st January 2000. Any date before the build does.
OLD = 946684800


def tracked_files():
    """Returns the hash that Git gives to the content of each file, by path."""
    output = subprocess.run(["git", "ls-files", "--stage", "-z"], check=True, capture_output=True)
    files = {}
    for entry in output.stdout.decode().split("\0"):
        if entry:
            details, path = entry.split("\t", 1)
            files[path] = details.split()[1]
    return files


def restore(record_path):
    """Gives an old date to the files that did not change since the list was written.

    The others get the present date.
    """
    # Until everything is built again, the list says nothing about what is in the folder.
    recorded = set()
    if record_path.exists():
        recorded = set(record_path.read_text(encoding="utf-8").split("\0"))
        record_path.unlink()
    files = tracked_files()
    same = {path for path, content in files.items() if f"{content} {path}" in recorded}
    follow = os.utime not in os.supports_follow_symlinks
    for path in files:
        os.utime(path, (OLD, OLD) if path in same else None, follow_symlinks=follow)
    print(f"{len(same)} of {len(files)} files are the same as in the cached build")


def record(record_path):
    """Writes the list of the files and of their content."""
    lines = [f"{content} {path}" for path, content in tracked_files().items()]
    record_path.write_text("\0".join(lines), encoding="utf-8")


if __name__ == "__main__":
    {"restore": restore, "record": record}[sys.argv[1]](pathlib.Path(sys.argv[2]))
