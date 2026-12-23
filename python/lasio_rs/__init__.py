"""lasio_rs: a lasio-compatible LAS reader/writer backed by Rust.

Drop-in for the commonly used subset of lasio 0.34::

    import lasio_rs as lasio

    las = lasio.read("well.las", ignore_header_errors=True)
    print(las.well.STRT.value, las.keys())
    gr = las["GR"]
    with open("out.las", "w") as f:
        las.write(f, version=2.0)

Parsing and data formatting are done by the ``lasio-rs`` Rust crate; the
object model (``LASFile``, ``SectionItems``, ``HeaderItem``, ``CurveItem``) is
lasio's, so attribute access, mutation and exceptions behave like lasio.
"""

from . import exceptions
from ._lasio_rs import LASIO_VERSION as _LASIO_VERSION
from ._lasio_rs import __rust_version__
from .las import JSONEncoder, Las, LASFile
from .las_items import CurveItem, HeaderItem, SectionItems
from .reader import check_for_path_obj  # noqa: F401

__version__ = "{} (lasio-rs {})".format(_LASIO_VERSION, __rust_version__)
__lasio_version__ = _LASIO_VERSION

__all__ = [
    "read",
    "LASFile",
    "Las",
    "HeaderItem",
    "CurveItem",
    "SectionItems",
    "JSONEncoder",
    "exceptions",
    "__version__",
    "__rust_version__",
]


def read(file_ref, **kwargs):
    """Read a LAS file (``lasio.read``).

    Arguments:
        file_ref (:term:`file-like object`, :class:`str` or
            :class:`pathlib.Path`): a filename, an open file object (whose
            ``read()`` returns ``str`` or ``bytes``), or a string containing
            the contents of a file.

    Keyword arguments are those of :func:`lasio.read`: ``ignore_header_errors``,
    ``ignore_comments``, ``ignore_data_comments``, ``mnemonic_case``,
    ``ignore_data``, ``engine``, ``use_normal_engine_for_wrapped``,
    ``read_policy``, ``null_policy``, ``accept_regexp_sub_recommendations``,
    ``index_unit``, ``dtypes``, ``encoding``, ``encoding_errors``,
    ``autodetect_encoding`` and ``autodetect_encoding_chars``.

    Returns:
        a :class:`lasio_rs.LASFile`
    """
    return LASFile(file_ref, **kwargs)
