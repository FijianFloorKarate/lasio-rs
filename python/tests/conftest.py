import os
import sys

import pytest

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(HERE))
EXAMPLES = os.path.join(REPO, "tests", "examples")
FIXTURES = os.path.join(REPO, "tests", "fixtures")

# Make python/parity importable (compare_lasio is reused by the tests).
sys.path.insert(0, os.path.join(os.path.dirname(HERE), "parity"))


def example(*parts):
    return os.path.join(EXAMPLES, *parts)


@pytest.fixture
def lasio():
    """The reference implementation (lasio 0.34); tests comparing against it
    are skipped when it is not installed."""
    return pytest.importorskip("lasio")
