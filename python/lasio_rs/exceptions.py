# Copied from lasio 0.34 (https://github.com/kinverarity1/lasio),
# Copyright (c) 2013-2020 Kent Inverarity and contributors, MIT License.
# Kept verbatim so that lasio_rs objects behave exactly like lasio's.
class LASDataError(Exception):

    """Error during reading of numerical data from LAS file."""

    pass


class LASHeaderError(Exception):

    """Error during reading of header data from LAS file."""

    pass


class LASUnknownUnitError(Exception):

    """Error of unknown unit in LAS file."""

    pass
