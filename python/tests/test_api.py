"""The lasio API subset used by SubGeo, Log Jam, SubGeo-app server and the
GeoBase pipeline, checked against lasio 0.34."""

import io
import os
import pathlib

import numpy as np
import pytest

import lasio_rs

from conftest import example

SAMPLE = example("sample.las")


def write_text(las, **kwargs):
    buf = io.StringIO()
    las.write(buf, **kwargs)
    return buf.getvalue()


# ---------------------------------------------------------------------------
# Module level
# ---------------------------------------------------------------------------


def test_version_strings():
    assert lasio_rs.__version__.startswith("0.34 (lasio-rs ")
    assert lasio_rs.__rust_version__ == "0.1.1"
    assert lasio_rs.__version__ == "0.34 (lasio-rs {})".format(lasio_rs.__rust_version__)


def test_exceptions_module():
    from lasio_rs import exceptions

    assert issubclass(exceptions.LASHeaderError, Exception)
    assert issubclass(exceptions.LASDataError, Exception)
    assert issubclass(exceptions.LASUnknownUnitError, Exception)


@pytest.mark.parametrize(
    "kwargs",
    [
        {},
        {"ignore_header_errors": True},
        {"ignore_header_errors": True, "index_unit": "ft"},
        {"ignore_header_errors": True, "ignore_data": True},
    ],
)
def test_read_signatures_match_lasio(lasio, kwargs):
    from compare_lasio import Recorder, compare_las

    a = lasio.read(SAMPLE, **kwargs)
    b = lasio_rs.read(SAMPLE, **kwargs)
    rec = Recorder()
    compare_las(rec, a, b, data=not kwargs.get("ignore_data"))
    assert rec.mismatches == []


def test_read_pathlib_path(lasio):
    a = lasio.read(pathlib.Path(SAMPLE))
    b = lasio_rs.read(pathlib.Path(SAMPLE))
    assert a.keys() == b.keys()
    assert np.array_equal(a.index, b.index)
    assert a.encoding == b.encoding


def test_read_stringio_and_closes_it(lasio):
    with open(SAMPLE, encoding="utf-8") as f:
        text = f.read()
    sa, sb = io.StringIO(text), io.StringIO(text)
    a = lasio.read(sa, ignore_header_errors=True)
    b = lasio_rs.read(sb, ignore_header_errors=True)
    assert a.keys() == b.keys()
    assert np.array_equal(a.data, b.data)
    # lasio closes the file object it was given.
    assert sa.closed and sb.closed
    assert getattr(b, "encoding") is None


def test_read_text_content(lasio):
    with open(SAMPLE, encoding="utf-8") as f:
        text = f.read()
    a = lasio.read(text)
    b = lasio_rs.read(text)
    assert write_text(a, version=2.0) == write_text(b, version=2.0)


def test_read_bytes_file_like():
    with open(SAMPLE, "rb") as f:
        raw = f.read()
    b = lasio_rs.read(io.BytesIO(raw))
    assert b.keys()[0] == "DEPT"
    assert len(b.index) == 3


def test_index_index_unit(lasio):
    b = lasio_rs.read(SAMPLE, ignore_header_errors=True, index_unit="ft")
    assert b.index_unit == "ft"
    assert b.index.dtype == np.float64
    assert lasio_rs.read(SAMPLE).index_unit == "M"
    assert np.allclose(b.depth_ft, b.index)


# ---------------------------------------------------------------------------
# LASFile
# ---------------------------------------------------------------------------


def test_lasfile_basics():
    las = lasio_rs.read(SAMPLE, ignore_header_errors=True)
    assert las.keys() == ["DEPT", "DT", "RHOB", "NPHI", "SFLU", "SFLA", "ILM", "ILD"]
    assert isinstance(las.index, np.ndarray) and las.index.dtype == np.float64
    assert las.index is las.curves[0].data
    assert np.array_equal(las["DT"], [123.45, 123.45, 123.45])
    assert las[1] is las["DT"]
    assert las.data.shape == (3, 8)
    assert las.data.astype(np.float64).dtype == np.float64
    assert "stuck at 625 meters" in las.other
    las.other = "replaced"
    assert las.other == "replaced"
    assert las.sections["Other"] == "replaced"


def test_missing_curve_raises_keyerror():
    las = lasio_rs.read(SAMPLE)
    with pytest.raises(KeyError):
        las["NOPE"]
    with pytest.raises(KeyError):
        las.curves["NOPE"]
    with pytest.raises(KeyError):
        las.well["NOPE"]
    with pytest.raises(IndexError):
        las.curves[99]
    with pytest.raises(IndexError):
        las[99]


def test_setitem_existing_and_new_curve(lasio):
    a = lasio.read(SAMPLE)
    b = lasio_rs.read(SAMPLE)
    for las in (a, b):
        las["DT"] = np.array([1.0, np.nan, 3.0])
        las["GR"] = np.array([10.0, 20.0, 30.0])
    assert b.keys() == a.keys() == ["DEPT", "DT", "RHOB", "NPHI", "SFLU", "SFLA", "ILM", "ILD", "GR"]
    assert np.array_equal(b["DT"], [1.0, np.nan, 3.0], equal_nan=True)
    assert write_text(a, version=2.0) == write_text(b, version=2.0)


def test_append_curve(lasio):
    a = lasio.read(SAMPLE)
    b = lasio_rs.read(SAMPLE)
    for las in (a, b):
        las.append_curve("RESD", np.array([1.5, 2.5, 3.5]), unit="OHMM", descr="Deep res")
    assert b.curves["RESD"].descr == "Deep res"
    assert b.curves["RESD"].unit == "OHMM"
    assert write_text(a, version=2.0) == write_text(b, version=2.0)


def test_df_matches_lasio(lasio):
    pd = pytest.importorskip("pandas")
    a = lasio.read(SAMPLE).df()
    b = lasio_rs.read(SAMPLE).df()
    pd.testing.assert_frame_equal(a, b, check_exact=True)
    assert b.index.name == "DEPT"
    assert list(b.columns) == ["DT", "RHOB", "NPHI", "SFLU", "SFLA", "ILM", "ILD"]


@pytest.mark.parametrize("name", ["sample_str_in_data.las", "data_characters.las", "sample_null.las"])
def test_dtypes_match_lasio(lasio, name):
    a = lasio.read(example(name), ignore_header_errors=True)
    b = lasio_rs.read(example(name), ignore_header_errors=True)
    for ca, cb in zip(a.curves, b.curves):
        assert ca.data.dtype == cb.data.dtype, ca.mnemonic
        assert ca.data.tolist() == cb.data.tolist() or np.array_equal(ca.data, cb.data, equal_nan=True)
    assert a.data.dtype == b.data.dtype


# ---------------------------------------------------------------------------
# Writing
# ---------------------------------------------------------------------------


@pytest.mark.parametrize("version", [2.0, 1.2, None])
def test_write_stringio_identical(lasio, version):
    kwargs = {} if version is None else {"version": version}
    a = lasio.read(SAMPLE, ignore_header_errors=True)
    b = lasio_rs.read(SAMPLE, ignore_header_errors=True)
    assert write_text(a, **kwargs) == write_text(b, **kwargs)
    # The writer's side effects on the header are lasio's too.
    assert repr(a.well.STRT) == repr(b.well.STRT)
    assert type(a.well.STRT.value) is type(b.well.STRT.value)


@pytest.mark.parametrize(
    "open_kwargs",
    [
        {"encoding": "ascii", "errors": "replace", "newline": "\n"},
        # No newline translation, then the platform default (\r\n on Windows).
        # The encoding is explicit so the test does not depend on the locale
        # (cp1252 on Windows before Python 3.15 cannot encode U+2551 here).
        {"encoding": "utf-8", "newline": ""},
        {"encoding": "utf-8"},
    ],
)
def test_write_real_files_identical(lasio, tmp_path, open_kwargs):
    a = lasio.read(example("encodings_cp1252.las"), ignore_header_errors=True)
    b = lasio_rs.read(example("encodings_cp1252.las"), ignore_header_errors=True)
    pa, pb = tmp_path / "a.las", tmp_path / "b.las"
    with open(pa, "w", **open_kwargs) as f:
        a.write(f, version=2.0)
    with open(pb, "w", **open_kwargs) as f:
        b.write(f, version=2.0)
    assert pa.read_bytes() == pb.read_bytes()


def test_write_to_path(lasio, tmp_path):
    a = lasio.read(SAMPLE)
    b = lasio_rs.read(SAMPLE)
    a.write(str(tmp_path / "a.las"), version=2.0)
    b.write(str(tmp_path / "b.las"), version=2.0)
    assert (tmp_path / "a.las").read_bytes() == (tmp_path / "b.las").read_bytes()


def build_app_lasfile(mod):
    """What the apps do when they create a LAS file from scratch."""
    las = mod.LASFile()
    las.well["WELL"] = mod.HeaderItem("WELL", value="Test #1")
    las.well["KB"] = mod.HeaderItem("KB", value=1523.5, unit="FT", descr="KELLY BUSHING")
    las.well["NULL"] = mod.HeaderItem("NULL", value=-999.25, descr="NULL VALUE")
    las.well["UWI"] = mod.HeaderItem("UWI", value="15007000080000", descr="UWI")
    las.other = "Generated\nby the app"
    depth = np.arange(100.0, 105.0, 0.5)
    gr = np.linspace(10, 100, len(depth))
    gr[2] = np.nan
    las.append_curve("DEPT", depth, unit="FT", descr="Depth")
    las.append_curve("GR", gr, unit="API", descr="Gamma")
    return las


def test_app_write_path(lasio):
    a = build_app_lasfile(lasio)
    b = build_app_lasfile(lasio_rs)
    ta, tb = write_text(a, version=2.0), write_text(b, version=2.0)
    assert ta == tb
    assert "-999.25" in tb  # NaN written as NULL
    assert " KB  .FT" in tb or "KB  .FT" in tb


def test_empty_lasfile_defaults(lasio):
    a, b = lasio.LASFile(), lasio_rs.LASFile()
    assert [i.mnemonic for i in a.version] == [i.mnemonic for i in b.version]
    assert [i.mnemonic for i in a.well] == [i.mnemonic for i in b.well]
    assert type(b.version.VERS.value) is float and b.version.VERS.value == 2.0
    assert np.isnan(b.well.STRT.value)
    assert b.well.NULL.value == -9999.25
    assert write_text(a, version=2.0) == write_text(b, version=2.0)


# ---------------------------------------------------------------------------
# Sections and items
# ---------------------------------------------------------------------------


def test_section_access():
    las = lasio_rs.read(SAMPLE, ignore_header_errors=True)
    assert isinstance(las.well, lasio_rs.SectionItems)
    las.well["KB"] = lasio_rs.HeaderItem("KB", value=100.0, unit="M", descr="KB")
    assert "KB" in las.well
    assert las.well["KB"].value == 100.0
    assert las.well.NULL.value == -999.25
    assert hasattr(las.well, "NULL") and hasattr(las.well, "STRT")
    assert hasattr(las.well, "STOP") and hasattr(las.well, "STEP")
    assert not hasattr(las.well, "NOT_THERE")
    assert las.well.STRT.value == 1670.0 and las.well.STEP.value == -0.125
    assert [item.mnemonic for item in las.well][:4] == ["STRT", "STOP", "STEP", "NULL"]
    assert len(las.params) == 7
    assert [p.mnemonic for p in las.params][0] == "BHT"
    assert las.curves[0].mnemonic == "DEPT"
    assert [c.mnemonic for c in las.curves[1:]] == las.keys()[1:]
    assert isinstance(las.curves[1:], lasio_rs.SectionItems)
    assert las.curves["NPHI"].descr == "4   NEUTRON POROSITY"
    assert len(las.curves) == 8
    # Case-insensitive mnemonic look-up like lasio (mnemonic_case="upper").
    assert las.well["null"] is las.well["NULL"]


def test_item_attributes_and_mutation():
    las = lasio_rs.read(SAMPLE)
    item = las.well["COMP"]
    assert (item.mnemonic, item.unit, item.value, item.descr) == (
        "COMP", "", "# ANY OIL COMPANY LTD.", "COMPANY")
    item.value = "NEW CO"
    assert las.well.COMP.value == "NEW CO"
    las.well.COMP = "OTHER CO"  # set_item_value via attribute
    assert las.well["COMP"].value == "OTHER CO"
    item.mnemonic = "COMPANY"
    assert las.well[item.mnemonic] is item
    curve = las.curves["RHOB"]
    assert isinstance(curve, lasio_rs.CurveItem)
    assert (curve.mnemonic, curve.unit, curve.descr, curve.value) == ("RHOB", "K/M3", "3  BULK DENSITY", "")
    assert curve.data is las["RHOB"]


def test_headeritem_constructor_and_repr(lasio):
    for kwargs in [
        dict(value="ABC"),
        dict(value=-999.25, descr="NULL VALUE"),
        dict(value=12.5, unit="M", descr="KB"),
    ]:
        a = lasio.HeaderItem("KB", **kwargs)
        b = lasio_rs.HeaderItem("KB", **kwargs)
        assert repr(a) == repr(b)
        assert (a.mnemonic, a.unit, a.value, a.descr) == (b.mnemonic, b.unit, b.value, b.descr)


def test_header_value_types_match_lasio(lasio):
    for name in ["sample.las", "UWI_API_leading_zero.las", "1.2/sample_inf_api_leading_zero.las"]:
        a = lasio.read(example(name), ignore_header_errors=True)
        b = lasio_rs.read(example(name), ignore_header_errors=True)
        for sa, sb in zip((a.version, a.well, a.params, a.curves), (b.version, b.well, b.params, b.curves)):
            for ia, ib in zip(sa, sb):
                assert type(ia.value) is type(ib.value), (name, ia.mnemonic)
                assert str(ia.value) == str(ib.value), (name, ia.mnemonic)


def test_api_uwi_kept_as_strings():
    las = lasio_rs.read(example("UWI_API_leading_zero.las"))
    assert isinstance(las.well["UWI"].value, str)
    assert las.well["UWI"].value.startswith("0")


# ---------------------------------------------------------------------------
# Errors
# ---------------------------------------------------------------------------


def test_header_error(lasio, tmp_path):
    p = tmp_path / "bad.las"
    p.write_text("~V\nVERS. 2.0 : v\nWRAP. NO : w\n~W\nSTRT.M 1 : start\nno period here\n"
                 "~C\nDEPT.M : depth\n~A\n1\n2\n", encoding="utf-8")
    with pytest.raises(lasio_rs.exceptions.LASHeaderError):
        lasio_rs.read(str(p))
    with pytest.raises(lasio.exceptions.LASHeaderError):
        lasio.read(str(p))
    las = lasio_rs.read(str(p), ignore_header_errors=True)
    assert las.keys() == ["DEPT"]


def test_unreadable_inputs(tmp_path):
    with pytest.raises(FileNotFoundError):
        lasio_rs.read(str(tmp_path / "missing.las"))
    p = tmp_path / "x.las"
    p.write_text("no\nsections\n", encoding="utf-8")
    with pytest.raises(KeyError):
        lasio_rs.read(str(p))
    p.write_bytes(b"LASF" + b"\0" * 300)
    with pytest.raises(OSError):
        lasio_rs.read(str(p))


def test_ragged_data_valueerror(lasio, tmp_path):
    p = tmp_path / "ragged.las"
    p.write_text("~V\nVERS. 2.0 : v\nWRAP. NO : w\n~C\nDEPT.M : d\nGR.API : g\n~A\n1 2 3\n2 3\n", encoding="utf-8")
    with pytest.raises(ValueError):
        lasio.read(str(p))
    with pytest.raises(ValueError):
        lasio_rs.read(str(p))


def test_encoding_detection_matches_lasio(lasio):
    for name in os.listdir(os.path.dirname(SAMPLE)):
        if name.startswith("encodings_"):
            a = lasio.read(example(name), ignore_header_errors=True)
            b = lasio_rs.read(example(name), ignore_header_errors=True)
            assert a.encoding == b.encoding, name
            assert a.well["COMP"].value == b.well["COMP"].value
