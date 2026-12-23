"""LAS writer (``lasio.writer``).

Adapted from lasio 0.34 (https://github.com/kinverarity1/lasio), Copyright (c)
2013-2020 Kent Inverarity and contributors, MIT License.

The side effects lasio's writer has on the ``LASFile`` (WRAP item, STRT/STOP/
STEP update, index units, standardized ~W/~P values) are performed here
exactly as lasio does them, on the Python objects. The text is produced by
lasio-rs (Rust): the header layout from ``str()`` of every item field, and the
~ASCII data lines from the numpy data array.
"""

import logging
import re
import textwrap
from copy import deepcopy

import numpy as np

from . import defaults
from .las_items import CurveItem, HeaderItem, SectionItems  # noqa: F401
from . import _lasio_rs

logger = logging.getLogger(__name__)

# printf formats the Rust formatter implements exactly like Python for
# float64/int64 values (one conversion; no %r, which shows numpy reprs).
_SIMPLE_FMT = re.compile(r"^[^%]*%[-+ #0]*\d*(?:\.\d*)?[diufFeEgGs][^%]*$")


def write(
    las,
    file_object,
    version=None,
    wrap=None,
    STRT=None,
    STOP=None,
    STEP=None,
    fmt="%.5f",
    column_fmt=None,
    len_numeric_field=None,
    lhs_spacer=" ",
    spacer=" ",
    data_width=79,
    header_width=60,
    data_section_header="~ASCII",
    mnemonics_header=False,
):
    """Write a LAS file (see :func:`lasio.writer.write`).

    Creating an output file is not the only side-effect of this function. It
    will also modify the STRT, STOP and STEP HeaderItems so that they correctly
    reflect the ~Data section's units and the actual first, last, and interval
    values, exactly as lasio does.
    """
    if column_fmt is None:
        column_fmt = {}
    if wrap is None:
        wrap = las.version["WRAP"] == "YES"
    elif wrap is True:
        las.version["WRAP"] = HeaderItem(
            "WRAP", "", "YES", "Multiple lines per depth step"
        )
    elif wrap is False:
        las.version["WRAP"] = HeaderItem("WRAP", "", "NO", "One line per depth step")

    version_section_to_write = deepcopy(las.version)

    assert version in (1.2, 2, None)
    if version is None:
        version = las.version["VERS"].value
    if version == 1.2:
        version_section_to_write.VERS = HeaderItem(
            "VERS", "", 1.2, "CWLS LOG ASCII STANDARD - VERSION 1.2"
        )
    elif version == 2:
        version_section_to_write.VERS = HeaderItem(
            "VERS", "", 2.0, "CWLS log ASCII Standard -VERSION 2.0"
        )

    index_changed = False
    stop_is_different = False

    if las.index_initial is not None:
        index_changed = not np.array_equal(las.index_initial, las.index)
        stop_is_different = las.index_initial[-1] != las.well.STOP.value
    else:
        index_changed = True

    if index_changed or stop_is_different:
        las.update_start_stop_step(STRT, STOP, STEP)

    las.update_units_from_index_curve()

    # ORDER_DEFINITIONS[version] raises KeyError for unknown versions, as in
    # lasio.writer.get_section_order_function.
    defaults.ORDER_DEFINITIONS[version]
    order_key = float(version)

    version_items = [_item_strings(i) for i in version_section_to_write.values()]
    # Widths are computed before standardize_value() is applied (lasio).
    well_widths = [str(i.value) for i in las.well.values()]
    for item in las.well.values():
        item.value = standardize_value(item.value, item.unit)
    well_items = [_item_strings(i, w) for i, w in zip(las.well.values(), well_widths)]
    curve_items = [_item_strings(i) for i in las.curves]
    param_widths = [str(i.value) for i in las.params.values()]
    for item in las.params.values():
        item.value = standardize_value(item.value, item.unit)
    param_items = [
        _item_strings(i, w) for i, w in zip(las.params.values(), param_widths)
    ]

    header = _lasio_rs.format_header(
        order_key,
        version_items,
        well_items,
        curve_items,
        param_items,
        las.other.splitlines(),
        header_width,
    )
    file_object.write(header)

    nrows, ncols = (0, 0)
    data_arr = None
    try:
        data_arr = las.data
        nrows, ncols = data_arr.shape
    except ValueError:
        logger.debug("Data section is empty")

    if len_numeric_field is None:
        len_numeric_field = 10
        test_fmt = fmt % np.pi
        while len(test_fmt) > (len_numeric_field - 1):
            len_numeric_field += 1

    def format_data_section_line(n, fmt, l=len_numeric_field, spacing_chars=" "):
        try:
            if np.isnan(n):
                value = str(las.well["NULL"].value)
            else:
                value = fmt % n
        except TypeError:
            value = str(n)

        if l != -1:
            result = value.rjust(l)
        else:
            result = value
        return spacing_chars + result

    def get_column_fmt(j):
        if j in column_fmt:
            return column_fmt[j]
        else:
            return fmt

    def get_left_spacing(j):
        if j == 0:
            return lhs_spacer
        return spacer

    if mnemonics_header:
        header_col_widths = []
        for col_idx in range(ncols):
            col_fmt = get_column_fmt(col_idx)
            left_spacing = get_left_spacing(col_idx)
            data_value = format_data_section_line(
                data_arr[0, col_idx], col_fmt, spacing_chars=left_spacing
            )
            header_col_widths.append(len(data_value))

        header_values = []
        for j, curve in enumerate(las.curves):
            col_width = header_col_widths[j]
            if len(curve.mnemonic) > (col_width - 1):
                width = len(curve.mnemonic) + 1
            else:
                width = col_width
            value = curve.mnemonic.rjust(width)
            header_values.append(value)

        data_section_header += " "
        if len(header_values):
            hv = header_values[0]
            for k in range(len(data_section_header)):
                if k < len(hv):
                    if hv[0] == " ":
                        hv = hv[1:]
            header_values = [hv] + header_values[1:]

        file_object.write(data_section_header + "".join(header_values) + "\n")
    else:
        file_object.write((data_section_header + " ").ljust(header_width, "-") + "\n")

    if nrows == 0 or ncols == 0:
        return

    fmts = [get_column_fmt(j) for j in range(ncols)]
    as_list = bool(wrap)
    out = _format_rows(
        las, data_arr, fmts, len_numeric_field, lhs_spacer, spacer, as_list,
        format_data_section_line, get_left_spacing,
    )
    if wrap:
        twrapper = textwrap.TextWrapper(width=data_width)
        chunks = []
        for depth_slice in out:
            for line in twrapper.wrap(depth_slice):
                chunks.append(line + "\n")
        file_object.write("".join(chunks))
    else:
        file_object.write(out)


def _item_strings(item, width_value=None):
    value = str(item.value)
    return (
        item.original_mnemonic,
        item.mnemonic,
        str(item.unit),
        value if width_value is None else width_value,
        value,
        str(item.descr),
    )


def _null_args(las):
    try:
        return str(las.well["NULL"].value), ""
    except KeyError as exc:
        return None, exc.args[0] if exc.args else "NULL"


def _format_rows(las, data_arr, fmts, len_numeric_field, lhs_spacer, spacer,
                 as_list, format_data_section_line, get_left_spacing):
    """Format the data rows in Rust where the result is guaranteed to be the
    same as lasio's per-element Python formatting; otherwise fall back to
    lasio's own formatting code."""
    dtype = data_arr.dtype
    kind = dtype.kind
    lnf = int(len_numeric_field)
    simple = all(isinstance(f, str) and _SIMPLE_FMT.match(f) for f in fmts)
    # "%s" % np.float32(x) differs from "%s" % float(x); other conversions
    # of narrower floats/ints go through the same Python float/int.
    no_str_conv = simple and all(_conv(f) != "s" for f in fmts)
    try:
        if kind == "f" and simple and (dtype == np.float64 or no_str_conv):
            null, null_error = _null_args(las)
            return _lasio_rs.format_data_float(
                np.asarray(data_arr, dtype=np.float64), fmts, lnf, lhs_spacer,
                spacer, null, null_error, as_list,
            )
        if simple and (kind == "i" or (kind == "u" and dtype.itemsize < 8)):
            return _lasio_rs.format_data_int(
                np.asarray(data_arr, dtype=np.int64), fmts, lnf, lhs_spacer,
                spacer, as_list,
            )
        if kind == "U":
            return _lasio_rs.format_data_str(
                data_arr.tolist(), lnf, lhs_spacer, spacer, as_list
            )
    except ValueError as exc:
        if not str(exc).startswith("unsupported format"):
            raise
    # Generic path: lasio's per-element formatting.
    nrows, ncols = data_arr.shape
    rows = []
    for i in range(nrows):
        depth_slice = ""
        for j in range(ncols):
            depth_slice += format_data_section_line(
                data_arr[i, j], fmts[j], spacing_chars=get_left_spacing(j)
            )
        rows.append(depth_slice)
    if as_list:
        return rows
    return "".join(r + "\n" for r in rows)


def _conv(fmt):
    m = re.search(r"%[-+ #0]*\d*(?:\.\d*)?([a-zA-Z])", fmt)
    return m.group(1) if m else ""


def standardize_value(value, unit=None):
    """Ensure that 0 is written instead of 'None' for numeric header lines."""
    if (unit) and (not value) and (value != 0):
        value = 0
    if value is None:
        value = ""
    return value


def get_formatter_function(order, left_width=None, middle_width=None):
    """Create function to format a LAS header item for output (lasio API)."""
    if left_width is None:
        left_width = 10
    if middle_width is None:
        middle_width = 40
    mnemonic_func = lambda mnemonic: mnemonic.ljust(left_width)  # noqa: E731
    middle_func = lambda unit, right_hand_item: (  # noqa: E731
        unit
        + " " * (middle_width - len(str(unit)) - len(right_hand_item))
        + right_hand_item
    )

    if order == "descr:value":
        return lambda item: "%s.%s : %s" % (
            mnemonic_func(item.original_mnemonic),
            middle_func(str(item.unit), str(item.descr)),
            item.value,
        )
    elif order == "value:descr":
        return lambda item: "%s.%s : %s" % (
            mnemonic_func(item.original_mnemonic),
            middle_func(str(item.unit), str(item.value)),
            item.descr,
        )


def get_section_order_function(
    section, version, order_definitions=defaults.ORDER_DEFINITIONS
):
    """Get a function that returns the order per the mnemonic and section."""
    section_orders = order_definitions[version][section]
    default_order = section_orders[0]
    orders = {}
    for order, mnemonics in section_orders[1:]:
        for mnemonic in mnemonics:
            orders[mnemonic] = order
    return lambda mnemonic: orders.get(mnemonic, default_order)


def get_section_widths(section_name, items, version, order_func):
    """Find minimum section widths fitting the content in *items*."""
    section_widths = {"left_width": None, "middle_width": None}
    if len(items) > 0:
        section_widths["left_width"] = max([len(i.original_mnemonic) for i in items])
        middle_widths = []
        for i in items:
            order = order_func(i.mnemonic)
            rhs_element = order.split(":")[0]
            middle_widths.append(len(str(i.unit)) + 1 + len(str(i[rhs_element])))
        section_widths["middle_width"] = max(middle_widths)
    return section_widths
