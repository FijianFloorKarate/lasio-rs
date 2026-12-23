"""Input handling for :func:`lasio_rs.read` (lasio's ``reader.open_file``).

Parsing itself is done in Rust (``lasio_rs._lasio_rs.read_las``); this module
only reproduces how lasio interprets ``file_ref`` (path, ``pathlib.Path``,
LAS text, or file-like object) and turns the native result into lasio
objects.
"""

import codecs
import io
import os

import numpy as np

from . import defaults
from .las_items import CurveItem, HeaderItem, SectionItems
from ._lasio_rs import read_las

ENCODING_KWARGS = (
    "encoding",
    "encoding_errors",
    "autodetect_encoding",
    "autodetect_encoding_chars",
)


def check_for_path_obj(file_ref):
    """Return the absolute path string for a :class:`pathlib.Path`."""
    try:
        from pathlib import Path
    except ImportError:  # pragma: no cover
        return file_ref
    if isinstance(file_ref, Path):
        return file_ref.absolute().__str__()
    return file_ref


def resolve_source(file_ref, encoding_kwargs):
    """Work out what to hand to the native reader.

    Returns ``(text, encoding, file_obj)``: the decoded LAS text, the
    encoding used to decode it (``None`` unless lasio would report one, i.e.
    when reading a file from disk) and a user-supplied file-like object that
    lasio closes after reading (or ``None``).
    """
    file_ref = check_for_path_obj(file_ref)
    if isinstance(file_ref, str):
        lines = file_ref.splitlines()
        first_line = lines[0]  # IndexError for "" exactly like lasio
        if len(lines) > 1:
            # LAS data as a string (lasio wraps it in a StringIO and ignores
            # the encoding keyword arguments).
            return file_ref, None, None
        filename = first_line
        text, encoding = open_with_codecs(filename, **encoding_kwargs)
        return text, encoding, None
    if hasattr(file_ref, "read"):
        content = file_ref.read()
        if isinstance(content, (bytes, bytearray, memoryview)):
            # Not something lasio supports (it expects text); decode it with
            # lasio's file rules rather than failing.
            content, _enc = decode_bytes(bytes(content), **_encoding_only(encoding_kwargs))
        elif not isinstance(content, str):
            raise TypeError(
                "file-like object returned {!r}, expected str or bytes".format(
                    type(content).__name__
                )
            )
        return content, None, file_ref
    if isinstance(file_ref, (bytes, bytearray)):
        # Not supported by lasio (it fails on bytes); treat as raw file
        # contents.
        content, _enc = decode_bytes(bytes(file_ref), **_encoding_only(encoding_kwargs))
        return content, None, None
    raise TypeError(
        "file_ref must be a filename, LAS text or a file-like object, not "
        "{!r}".format(type(file_ref).__name__)
    )


def _encoding_only(kwargs):
    return {k: v for k, v in kwargs.items() if k in ENCODING_KWARGS}


def open_with_codecs(
    filename,
    encoding=None,
    encoding_errors="replace",
    autodetect_encoding=True,
    autodetect_encoding_chars=4000,
):
    """Read and decode a file exactly like ``lasio.reader.open_with_codecs``
    followed by ``file_obj.read()``: UTF-8 BOM check, then ``chardet`` (if
    installed) on the first ``autodetect_encoding_chars`` bytes, then the
    ad-hoc ascii/windows-1252/latin-1 test; decoding uses ``io.open`` text
    mode (universal newlines, locale default when the encoding is unknown).

    Returns ``(text, encoding)``.
    """
    # Same calls, so the same exceptions (FileNotFoundError, ...) as lasio.
    os.path.getsize(filename)
    with open(filename, mode="rb") as f:
        raw = f.read()
    return decode_bytes(
        raw,
        encoding=encoding,
        encoding_errors=encoding_errors,
        autodetect_encoding=autodetect_encoding,
        autodetect_encoding_chars=autodetect_encoding_chars,
    )


def decode_bytes(
    raw,
    encoding=None,
    encoding_errors="replace",
    autodetect_encoding=True,
    autodetect_encoding_chars=4000,
):
    """lasio's encoding detection and decoding applied to bytes in memory."""
    if autodetect_encoding_chars:
        nbytes = int(autodetect_encoding_chars)
    else:
        nbytes = None

    if raw[: min(32, len(raw))].startswith(codecs.BOM_UTF8):
        encoding = "utf-8-sig"
        autodetect_encoding = False

    if (autodetect_encoding) and (not encoding):
        sample = raw if nbytes is None else raw[:nbytes]
        encoding = get_encoding(autodetect_encoding, sample)
        autodetect_encoding = False

    if (not autodetect_encoding) and (not encoding):
        encoding = adhoc_test_encoding(raw)

    with io.TextIOWrapper(io.BytesIO(raw), encoding=encoding, errors=encoding_errors) as f:
        text = f.read()
    return text, encoding


def adhoc_test_encoding(raw):
    """``lasio.reader.adhoc_test_encoding`` on bytes in memory."""
    test_encodings = ["ascii", "windows-1252", "latin-1"]
    encoding = None
    for i in test_encodings:
        encoding = i
        with io.TextIOWrapper(io.BytesIO(raw), encoding=encoding) as f:
            try:
                f.readline()
                break
            except UnicodeDecodeError:
                pass
            encoding = None
    return encoding


def get_encoding(auto, raw):
    """``lasio.reader.get_encoding``: chardet if it is installed."""
    if auto is True:
        try:
            import chardet
        except ImportError:
            return None
    elif auto.lower() == "chardet":
        import chardet
    result = chardet.detect(raw)
    return result["encoding"]


def _dtype_code(dtype):
    if dtype is float or dtype in ("float", "f", "float64"):
        return "float"
    if dtype is int or dtype in ("int", "i", "int64"):
        return "int"
    if dtype is str or dtype in ("str", "U", "unicode"):
        return "str"
    try:
        kind = np.dtype(dtype).kind
    except TypeError:
        kind = None
    if kind == "f":
        return "float"
    if kind in ("i", "u"):
        return "int"
    if kind == "U":
        return "str"
    raise ValueError(
        "lasio_rs supports dtypes float, int and str only (got {!r})".format(dtype)
    )


def normalise_dtypes(dtypes):
    if isinstance(dtypes, str):
        return dtypes
    if dtypes is False:
        return False
    if isinstance(dtypes, dict):
        return {k: _dtype_code(v) for k, v in dtypes.items()}
    return [_dtype_code(d) for d in dtypes]


def normalise_policy(policy):
    if isinstance(policy, str) or policy is None:
        return policy
    items = []
    for item in policy:
        if isinstance(item, tuple) and len(item) == 2:
            pattern, sub = item
            if hasattr(pattern, "pattern"):
                pattern = pattern.pattern
            items.append((pattern, sub))
        else:
            items.append(item)
    return items


def _value(v):
    """Native header values -> the types lasio's reader produces."""
    t = type(v)
    if t is int:
        return np.int64(v)
    if t is float:
        return np.float64(v)
    return v


def _header_section(payload):
    _, transforms, items = payload
    section = SectionItems()
    section.mnemonic_transforms = transforms
    for original, session, unit, value, descr in items:
        item = HeaderItem(original, unit, _value(value), descr)
        list.append(section, item)
        item.set_session_mnemonic_only(session)
    return section


def _curves_section(payload):
    _, transforms, items, width = payload
    section = SectionItems()
    section.mnemonic_transforms = transforms
    for original, session, unit, value, descr, data in items:
        if isinstance(data, list):
            data = np.array(data, dtype="<U%d" % width)
        item = CurveItem(original, unit, _value(value), descr, data)
        list.append(section, item)
        item.set_session_mnemonic_only(session)
    return section


def _curves_as_header_items(payload, has_data):
    """LAS 3.0 ~Log_Definition: lasio stores HeaderItems with a ``data``
    attribute in ``las.curves``."""
    _, transforms, items, width = payload
    section = SectionItems()
    section.mnemonic_transforms = transforms
    for original, session, unit, value, descr, data in items:
        if isinstance(data, list):
            data = np.array(data, dtype="<U%d" % width)
        item = HeaderItem(original, unit, _value(value), descr)
        item.data = data if has_data else None
        list.append(section, item)
        item.set_session_mnemonic_only(session)
    return section


def build_sections(result, ignore_data=False):
    """Convert the native reader's result into lasio's ``sections`` dict."""
    sections = {}
    for name, payload in result["sections"]:
        if name == "Version" and result["version_is_default"]:
            section = defaults.get_default_items()["Version"]
        elif name == "Well" and result["well_is_default"]:
            section = defaults.get_default_items()["Well"]
        elif payload[0] == "text":
            section = payload[1]
        elif payload[0] == "curves":
            if name == "Curves" and result["curves_are_header_items"]:
                section = _curves_as_header_items(payload, not ignore_data)
            else:
                section = _curves_section(payload)
        else:
            section = _header_section(payload)
        sections[name] = section
    return sections


def read(file_ref, read_kwargs, encoding_kwargs):
    """Read ``file_ref``; returns ``(sections, index_unit, encoding)``."""
    file_obj = None
    try:
        text, encoding, file_obj = resolve_source(file_ref, encoding_kwargs)
        result = read_las(text, **read_kwargs)
    finally:
        if file_obj is not None and hasattr(file_obj, "close"):
            file_obj.close()
    sections = build_sections(result, ignore_data=read_kwargs.get("ignore_data", False))
    return sections, result["index_unit"], encoding
