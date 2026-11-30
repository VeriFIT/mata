"""The extension modules share one libmata, and with it the state that libmata keeps per process."""

import os
import subprocess
import sys

# The `nfa` module allocates first, which selects the allocator of `Delta` from MATA_DELTA_ALLOCATOR. An invalid value
#  set afterwards must not matter to the `strings` module: with a copy of libmata of its own, it would select again on
#  its first allocation and raise.
SCRIPT = """
import os
os.environ["MATA_DELTA_ALLOCATOR"] = "std"
import libmata.nfa.nfa as mata_nfa
import libmata.nfa.strings as strings
aut = mata_nfa.Nfa(4)
aut.make_initial_state(0)
aut.make_final_state(3)
aut.add_transition(0, 1, 1)
aut.add_transition(1, 0, 2)
aut.add_transition(2, 1, 3)
os.environ["MATA_DELTA_ALLOCATOR"] = "invalid"
print(len(strings.noodlify(aut, 0)))
"""


def test_modules_share_the_delta_allocator_selection():
    # A fresh interpreter: in this one, earlier tests have already made every module allocate.
    environment = {key: value for key, value in os.environ.items() if key != "MATA_DELTA_ALLOCATOR"}
    result = subprocess.run(
        [sys.executable, "-c", SCRIPT],
        capture_output=True,
        text=True,
        env=environment,
        check=False,
        timeout=60,
    )
    assert result.returncode == 0, result.stderr
    assert result.stdout.strip() == "1"
