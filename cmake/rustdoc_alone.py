#!/usr/bin/env python3
"""Runs rustdoc with a folder for each crate, for a check of the documentation that nobody reads.

All crates usually go to the same folder. Each one then waits for the others, and writes the search
index of all of them again, which takes most of the time when there are many.

The real rustdoc is in the environment variable ENGINE_RUSTDOC.
"""

import os
import sys


def alone(arguments):
    """Returns the arguments of rustdoc with the folder of the crate as the output.

    Cargo also asks for the version, without a crate nor an output.
    """
    if "--crate-name" not in arguments or "-o" not in arguments:
        return arguments
    crate = arguments[arguments.index("--crate-name") + 1]
    output = arguments.index("-o") + 1
    folder = os.path.join(arguments[output], crate)
    return [*arguments[:output], folder, *arguments[output + 1 :]]


rustdoc = os.environ["ENGINE_RUSTDOC"]
os.execv(rustdoc, [rustdoc, *alone(sys.argv[1:])])
