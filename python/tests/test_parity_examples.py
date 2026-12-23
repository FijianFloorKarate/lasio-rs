"""Run the parity harness (python/parity/compare_lasio.py) on every LAS file
in tests/examples and tests/fixtures: lasio_rs must match lasio 0.34 on every
compared field and on the written bytes."""

import os

import pytest

from conftest import EXAMPLES, FIXTURES

pytest.importorskip("lasio")
import compare_lasio  # noqa: E402

FILES = compare_lasio.find_las_files([EXAMPLES, FIXTURES])

# Files lasio itself cannot read: LAS 3.0 files with several ~A sections, one
# of which makes lasio's numpy engine (np.genfromtxt + max_rows) return a 0-d
# array that lasio then fails to iterate ("TypeError: iteration over a 0-d
# array"). lasio-rs reads them. Documented in python/README.md.
LASIO_FAILS = {
    "0-d Array #1 (MS).las",
    "0-d Array #2 (MS).las",
    "0-d Array #3 (MS).las",
}

SCENARIOS = dict(compare_lasio.FILE_SCENARIOS)


def ids(path):
    return os.path.relpath(path, os.path.dirname(EXAMPLES))


@pytest.mark.parametrize("scenario", list(SCENARIOS))
@pytest.mark.parametrize("path", FILES, ids=ids)
def test_parity(path, scenario):
    rec, _status = SCENARIOS[scenario](path)
    assert rec.mismatches == [], "\n".join("{}: {}".format(f, d) for f, d in rec.mismatches)
    if os.path.basename(path) in LASIO_FAILS:
        # (with ignore_data=True lasio reads them too)
        if scenario != "ignore_data=True":
            assert rec.lasio_only_errors, "lasio now reads {}?".format(path)
        assert all("lasio: TypeError" in d for _, d in rec.lasio_only_errors)
    else:
        assert rec.lasio_only_errors == []


def test_synthetic_write_path():
    rec, _ = compare_lasio.scenario_synthetic()
    assert rec.mismatches == []


def test_error_behaviour(tmp_path):
    for label, rec, _status, _excs in compare_lasio.scenario_errors(str(tmp_path)):
        assert rec.mismatches == [], label
