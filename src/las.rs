//! The [`LasFile`] type (`lasio.LASFile`).

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

use crate::dataframe::DataFrame;
use crate::defaults;
use crate::encoding::{decode_file_bytes, DecodeOptions, EncodingErrors};
use crate::error::{LasError, Result};
use crate::items::{CurveItem, HeaderItem, SectionItems};
use crate::json::{curve_data_json, Json};
use crate::pyfmt::{float_repr, py_strip};
use crate::reader::{
    determine_section_type, find_sections, get_substitutions, inspect_data_section,
    parse_header_items_section, read_data_section_fast, read_data_section_normal,
    read_other_section, split_lines, DTypes, Delimiter, MnemonicCase, NormalEngineParams,
    ParsedSection, Policy, SectionType,
};
use crate::value::{CurveData, DType, DataArray, DataValue, Value};
use crate::writer::{self, WriteOptions};

/// Data-section parsing engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Engine {
    /// Fast numeric reader (lasio's `"numpy"` engine, `numpy.genfromtxt`).
    /// Falls back to [`Engine::Normal`] for anything that is not plain
    /// whitespace-separated numbers. Only used when the file is not wrapped,
    /// the null policy is `"strict"` and dtypes are `Auto`, as in lasio.
    #[default]
    Numpy,
    /// The general line-by-line reader (handles wrapping, substitutions,
    /// strings, delimiters, dtypes).
    Normal,
}

/// Options for reading a LAS file (the keyword arguments of `lasio.read`).
#[derive(Debug, Clone)]
pub struct ReadOptions {
    /// Log header-line parse errors as warnings instead of failing.
    pub ignore_header_errors: bool,
    /// Header lines whose first character equals one of these are ignored.
    pub ignore_comments: Vec<String>,
    /// Data lines starting with this prefix are ignored.
    pub ignore_data_comments: String,
    /// Mnemonic case transformation (default: upper).
    pub mnemonic_case: MnemonicCase,
    /// Read only the header sections.
    pub ignore_data: bool,
    /// Data engine.
    pub engine: Engine,
    /// Force the normal engine for wrapped files (default true).
    pub use_normal_engine_for_wrapped: bool,
    /// Read policy (default `"default"`).
    pub read_policy: Policy,
    /// Null policy (default `"strict"`).
    pub null_policy: Policy,
    /// Accept the recommendation to drop hyphen run-on substitutions when
    /// every sampled data line contains a hyphen (default true).
    pub accept_regexp_sub_recommendations: bool,
    /// Force the index unit (anything containing "m" becomes "m").
    pub index_unit: Option<String>,
    /// Curve dtypes.
    pub dtypes: DTypes,
    /// Character encoding (overridden by a UTF-8 BOM).
    pub encoding: Option<String>,
    /// Encoding error handling.
    pub encoding_errors: EncodingErrors,
    /// Auto-detect the encoding (heuristic replacement for chardet).
    pub autodetect_encoding: bool,
    /// Bytes sampled for auto-detection (`None`/0 = whole file).
    pub autodetect_encoding_chars: Option<usize>,
}

impl Default for ReadOptions {
    fn default() -> Self {
        ReadOptions {
            ignore_header_errors: false,
            ignore_comments: vec!["#".to_string()],
            ignore_data_comments: "#".to_string(),
            mnemonic_case: MnemonicCase::Upper,
            ignore_data: false,
            engine: Engine::Numpy,
            use_normal_engine_for_wrapped: true,
            read_policy: Policy::named("default"),
            null_policy: Policy::named("strict"),
            accept_regexp_sub_recommendations: true,
            index_unit: None,
            dtypes: DTypes::Auto,
            encoding: None,
            encoding_errors: EncodingErrors::Replace,
            autodetect_encoding: true,
            autodetect_encoding_chars: Some(4000),
        }
    }
}

impl ReadOptions {
    /// Default options.
    pub fn new() -> Self {
        Self::default()
    }
    /// Set `ignore_header_errors`.
    pub fn ignore_header_errors(mut self, v: bool) -> Self {
        self.ignore_header_errors = v;
        self
    }
    /// Set `ignore_comments`.
    pub fn ignore_comments<S: Into<String>>(mut self, v: impl IntoIterator<Item = S>) -> Self {
        self.ignore_comments = v.into_iter().map(Into::into).collect();
        self
    }
    /// Set `ignore_data_comments`.
    pub fn ignore_data_comments(mut self, v: impl Into<String>) -> Self {
        self.ignore_data_comments = v.into();
        self
    }
    /// Set `mnemonic_case`.
    pub fn mnemonic_case(mut self, v: MnemonicCase) -> Self {
        self.mnemonic_case = v;
        self
    }
    /// Set `ignore_data`.
    pub fn ignore_data(mut self, v: bool) -> Self {
        self.ignore_data = v;
        self
    }
    /// Set `engine`.
    pub fn engine(mut self, v: Engine) -> Self {
        self.engine = v;
        self
    }
    /// Set `use_normal_engine_for_wrapped`.
    pub fn use_normal_engine_for_wrapped(mut self, v: bool) -> Self {
        self.use_normal_engine_for_wrapped = v;
        self
    }
    /// Set `read_policy`.
    pub fn read_policy(mut self, v: impl Into<Policy>) -> Self {
        self.read_policy = v.into();
        self
    }
    /// Set `null_policy`.
    pub fn null_policy(mut self, v: impl Into<Policy>) -> Self {
        self.null_policy = v.into();
        self
    }
    /// Set `accept_regexp_sub_recommendations`.
    pub fn accept_regexp_sub_recommendations(mut self, v: bool) -> Self {
        self.accept_regexp_sub_recommendations = v;
        self
    }
    /// Set `index_unit`.
    pub fn index_unit(mut self, v: impl Into<String>) -> Self {
        self.index_unit = Some(v.into());
        self
    }
    /// Set `dtypes`.
    pub fn dtypes(mut self, v: DTypes) -> Self {
        self.dtypes = v;
        self
    }
    /// Set `encoding`.
    pub fn encoding(mut self, v: impl Into<String>) -> Self {
        self.encoding = Some(v.into());
        self
    }
    /// Set `encoding_errors`.
    pub fn encoding_errors(mut self, v: EncodingErrors) -> Self {
        self.encoding_errors = v;
        self
    }
    /// Set `autodetect_encoding`.
    pub fn autodetect_encoding(mut self, v: bool) -> Self {
        self.autodetect_encoding = v;
        self
    }
    /// Set `autodetect_encoding_chars`.
    pub fn autodetect_encoding_chars(mut self, v: Option<usize>) -> Self {
        self.autodetect_encoding_chars = v;
        self
    }

    fn decode_options(&self) -> DecodeOptions {
        DecodeOptions {
            encoding: self.encoding.clone(),
            encoding_errors: self.encoding_errors,
            autodetect_encoding: self.autodetect_encoding,
            autodetect_encoding_chars: self.autodetect_encoding_chars,
        }
    }
}

/// A non-standard section (LAS 3.0 sections, `~SPECIAL INFORMATION`, …).
#[derive(Debug, Clone, PartialEq)]
pub enum Section {
    /// Header items.
    Header(SectionItems<HeaderItem>),
    /// Curve items (a `~C…_…` section in a pre-3.0 file).
    Curves(SectionItems<CurveItem>),
    /// Free text.
    Text(String),
}

/// A borrowed view of any section.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SectionRef<'a> {
    /// Header items.
    Header(&'a SectionItems<HeaderItem>),
    /// Curve items.
    Curves(&'a SectionItems<CurveItem>),
    /// Free text.
    Text(&'a str),
}

impl SectionRef<'_> {
    /// Number of items (characters for text).
    pub fn len(&self) -> usize {
        match self {
            SectionRef::Header(s) => s.len(),
            SectionRef::Curves(s) => s.len(),
            SectionRef::Text(t) => t.len(),
        }
    }

    /// True if empty.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Session mnemonics (empty for text).
    pub fn keys(&self) -> Vec<String> {
        match self {
            SectionRef::Header(s) => s.keys(),
            SectionRef::Curves(s) => s.keys(),
            SectionRef::Text(_) => Vec::new(),
        }
    }

    /// The header items, if this is a header section.
    pub fn as_header(&self) -> Option<&SectionItems<HeaderItem>> {
        match self {
            SectionRef::Header(s) => Some(s),
            _ => None,
        }
    }

    /// The curve items, if this is a curve section.
    pub fn as_curves(&self) -> Option<&SectionItems<CurveItem>> {
        match self {
            SectionRef::Curves(s) => Some(s),
            _ => None,
        }
    }

    /// The text, if this is a text section.
    pub fn as_text(&self) -> Option<&str> {
        match self {
            SectionRef::Text(t) => Some(t),
            _ => None,
        }
    }

    fn json(&self) -> Json {
        match self {
            SectionRef::Text(t) => Json::Str(t.to_string()),
            SectionRef::Header(s) => dictview_json(s.dictview()),
            SectionRef::Curves(s) => dictview_json(s.dictview()),
        }
    }
}

fn dictview_json(view: Vec<(String, Value)>) -> Json {
    Json::Object(
        view.iter()
            .map(|(k, v)| (k.clone(), Json::from(v)))
            .collect(),
    )
}

/// What to pass to [`LasFile::stack_curves`].
#[derive(Debug, Clone, PartialEq)]
pub enum StackSpec {
    /// A mnemonic prefix shared by all curves to stack.
    Stub(String),
    /// An explicit list of mnemonics.
    List(Vec<String>),
}

impl From<&str> for StackSpec {
    fn from(s: &str) -> Self {
        StackSpec::Stub(s.to_string())
    }
}
impl From<Vec<&str>> for StackSpec {
    fn from(v: Vec<&str>) -> Self {
        StackSpec::List(v.into_iter().map(String::from).collect())
    }
}
impl From<Vec<String>> for StackSpec {
    fn from(v: Vec<String>) -> Self {
        StackSpec::List(v)
    }
}
impl<const N: usize> From<[&str; N]> for StackSpec {
    fn from(v: [&str; N]) -> Self {
        StackSpec::List(v.iter().map(|s| s.to_string()).collect())
    }
}

/// Where to put units in CSV output (`units_loc`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UnitsLoc {
    /// On a separate line after the mnemonics (default).
    #[default]
    Line,
    /// `MNEM [unit]`
    Brackets,
    /// `MNEM (unit)`
    Parentheses,
    /// Units are not written.
    None,
}

/// Header-line choice for CSV output.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum CsvHeader {
    /// Use the curves' values (original mnemonics / units).
    #[default]
    Auto,
    /// Use these strings.
    Custom(Vec<String>),
    /// Omit.
    Omit,
}

/// Options for [`LasFile::to_csv`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CsvOptions {
    /// Mnemonic header line.
    pub mnemonics: CsvHeader,
    /// Units.
    pub units: CsvHeader,
    /// Units placement.
    pub units_loc: UnitsLoc,
    /// Field delimiter (default `,`).
    pub delimiter: char,
    /// Line terminator (default `\n`).
    pub lineterminator: String,
}

impl Default for CsvOptions {
    fn default() -> Self {
        CsvOptions {
            mnemonics: CsvHeader::Auto,
            units: CsvHeader::Auto,
            units_loc: UnitsLoc::Line,
            delimiter: ',',
            lineterminator: "\n".to_string(),
        }
    }
}

/// A LAS file: header sections plus curve data (`lasio.LASFile`).
#[derive(Debug, Clone, PartialEq)]
pub struct LasFile {
    /// ~Version section.
    pub version: SectionItems<HeaderItem>,
    /// ~Well section.
    pub well: SectionItems<HeaderItem>,
    /// ~Curves section (with data).
    pub curves: SectionItems<CurveItem>,
    /// ~Parameter section.
    pub params: SectionItems<HeaderItem>,
    /// ~Other section text.
    pub other: String,
    /// Additional sections in file order, keyed by title without `~`.
    pub extra_sections: Vec<(String, Section)>,
    /// Encoding used to decode the file, if read from bytes/disk.
    pub encoding: Option<String>,
    /// Detected or forced unit of the index curve (`"M"`, `"FT"`, `".1IN"`…).
    pub index_unit: Option<String>,
    /// Copy of the index curve as read, used by the writer to decide
    /// whether STRT/STOP/STEP need updating.
    pub index_initial: Option<CurveData>,
}

impl Default for LasFile {
    fn default() -> Self {
        LasFile {
            version: defaults::default_version_section(),
            well: defaults::default_well_section(),
            curves: SectionItems::new(),
            params: SectionItems::new(),
            other: String::new(),
            extra_sections: Vec::new(),
            encoding: None,
            index_unit: None,
            index_initial: None,
        }
    }
}

impl std::str::FromStr for LasFile {
    type Err = LasError;
    fn from_str(s: &str) -> Result<Self> {
        LasFile::from_text(s, &ReadOptions::default())
    }
}

impl LasFile {
    /// An empty LAS file with lasio's default ~Version and ~Well sections.
    pub fn new() -> Self {
        Self::default()
    }

    /// Read a LAS file from disk with default options.
    pub fn read<P: AsRef<Path>>(path: P) -> Result<LasFile> {
        Self::read_with(path, &ReadOptions::default())
    }

    /// Read a LAS file from disk.
    ///
    /// With the `url` cargo feature, a path that starts with `http://` or
    /// `https://` is fetched over HTTP instead (lasio does the same for
    /// strings starting with `http`); see [`LasFile::read_url`].
    pub fn read_with<P: AsRef<Path>>(path: P, opts: &ReadOptions) -> Result<LasFile> {
        #[cfg(feature = "url")]
        if let Some(s) = path.as_ref().to_str() {
            if s.starts_with("http://") || s.starts_with("https://") {
                return Self::read_url_with(s, opts);
            }
        }
        let bytes = std::fs::read(path.as_ref())?;
        Self::from_bytes(&bytes, opts)
    }

    /// Read a LAS file from an `http://` (or, with `url-tls`, `https://`)
    /// URL with default options. Requires the `url` cargo feature.
    #[cfg(feature = "url")]
    pub fn read_url(url: &str) -> Result<LasFile> {
        Self::read_url_with(url, &ReadOptions::default())
    }

    /// Read a LAS file from a URL with options. Requires the `url` feature.
    /// The response body is decoded exactly like a file's bytes.
    #[cfg(feature = "url")]
    pub fn read_url_with(url: &str, opts: &ReadOptions) -> Result<LasFile> {
        let response = ureq::get(url)
            .call()
            .map_err(|e| LasError::Io(std::io::Error::other(format!("GET {url}: {e}"))))?;
        let mut bytes = Vec::new();
        response.into_body().into_reader().read_to_end(&mut bytes)?;
        Self::from_bytes(&bytes, opts)
    }

    /// Read LAS content from bytes, decoding them first.
    pub fn from_bytes(bytes: &[u8], opts: &ReadOptions) -> Result<LasFile> {
        let (text, encoding) = decode_file_bytes(bytes, &opts.decode_options())?;
        let mut las = Self::from_text(&text, opts)?;
        las.encoding = encoding;
        Ok(las)
    }

    /// Read LAS content from a reader (bytes are decoded as for files).
    pub fn from_reader<R: Read>(mut reader: R, opts: &ReadOptions) -> Result<LasFile> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes)?;
        Self::from_bytes(&bytes, opts)
    }

    /// Read LAS content from an already-decoded string.
    pub fn from_text(text: &str, opts: &ReadOptions) -> Result<LasFile> {
        let mut las = LasFile::new();
        las.read_text(text, opts)?;
        Ok(las)
    }

    fn set_section(&mut self, name: String, section: Section) {
        if let Some(e) = self.extra_sections.iter_mut().find(|(k, _)| *k == name) {
            e.1 = section;
        } else {
            self.extra_sections.push((name, section));
        }
    }

    fn read_text(&mut self, text: &str, opts: &ReadOptions) -> Result<()> {
        if text.starts_with("LASF") {
            return Err(LasError::NotLas(
                "This is a LASer file (i.e. LiDAR data), not a Log ASCII Standard file".into(),
            ));
        }
        let lines = split_lines(text);

        let mut provisional_version = Value::Float(2.0);
        let mut provisional_wrapped = Value::Str("YES".into());
        let mut provisional_null = Value::None;
        let mut provisional_delimiter = Value::Str("SPACE".into());

        let section_positions = find_sections(&lines);
        if section_positions.is_empty() {
            return Err(LasError::Key(
                "No ~ sections found. Is this a LAS file?".into(),
            ));
        }

        let mut data_section_indices = Vec::new();
        let mut las3_data_section_indices = Vec::new();
        let las3_indicators = ["_DATA", "_PARAMETER", "_DEFINITION"];

        for (i, pos) in section_positions.iter().enumerate() {
            let title = &pos.title;
            let stype = determine_section_type(title);
            log::debug!(
                "Parsing {:?} section at lines {}-{} {}",
                stype,
                pos.first_line + 1,
                pos.last_line + 1,
                title
            );
            let title_rest: String = title.chars().skip(1).collect();
            let second = title.chars().nth(1);
            match stype {
                SectionType::HeaderItems => {
                    let sct = parse_header_items_section(
                        &lines,
                        (pos.first_line, pos.last_line),
                        &provisional_version,
                        opts.ignore_header_errors,
                        opts.mnemonic_case,
                        &opts.ignore_comments,
                    )?;
                    if let Some(v) = sct.value_of("VERS") {
                        provisional_version = v;
                    }
                    if let Some(v) = sct.value_of("WRAP") {
                        provisional_wrapped = v;
                    }
                    if let Some(v) = sct.value_of("NULL") {
                        provisional_null = v;
                    }
                    if let Some(v) = sct.value_of("DLM") {
                        provisional_delimiter = v;
                    }
                    let upper_rest = title_rest.to_uppercase();
                    let las3_section = las3_indicators.iter().any(|s| upper_rest.contains(s));
                    let v3 = provisional_version.as_f64() == Some(3.0);
                    if (second == Some('C') && !title.contains('_'))
                        || title.contains("~Log_Definition")
                    {
                        self.curves = sct.into_curves();
                    } else if (second == Some('P') && !title.contains('_'))
                        || title.contains("~Log_Parameter")
                    {
                        self.params = sct.into_header();
                    } else if v3 && las3_section {
                        let s = match sct {
                            ParsedSection::Header(h) => Section::Header(h),
                            ParsedSection::Curves(c) => Section::Curves(c),
                        };
                        self.set_section(title_rest, s);
                    } else if second == Some('V') {
                        self.version = sct.into_header();
                    } else if second == Some('W') {
                        self.well = sct.into_header();
                    } else {
                        let s = match sct {
                            ParsedSection::Header(h) => Section::Header(h),
                            ParsedSection::Curves(c) => Section::Curves(c),
                        };
                        self.set_section(title_rest, s);
                    }
                }
                SectionType::HeaderOther => {
                    let contents = read_other_section(&lines, pos.first_line, pos.last_line);
                    if second == Some('O') {
                        self.other = contents;
                    } else {
                        self.set_section(title_rest, Section::Text(contents));
                    }
                }
                SectionType::Data => data_section_indices.push(i),
                SectionType::Las3Data => las3_data_section_indices.push(i),
            }
        }

        let delimiter = Delimiter::from_dlm(&provisional_delimiter)?;
        let read_policy = if delimiter == Delimiter::Comma {
            Policy::named("comma-delimiter")
        } else {
            opts.read_policy.clone()
        };
        let subs = get_substitutions(&read_policy, &opts.null_policy)?;
        let mut regexp_subs = subs.regexp_subs.clone();

        if !opts.ignore_data {
            let mut engine = opts.engine;
            let wrapped = provisional_wrapped == "YES";
            if (wrapped || !opts.null_policy.is_named("strict") || opts.dtypes != DTypes::Auto)
                && engine != Engine::Normal
            {
                log::warn!("Only engine='normal' can read wrapped files");
                if opts.use_normal_engine_for_wrapped {
                    engine = Engine::Normal;
                }
            }

            if data_section_indices.is_empty() && !las3_data_section_indices.is_empty() {
                data_section_indices = las3_data_section_indices;
            }

            for &idx in &data_section_indices {
                let pos = &section_positions[idx];
                let line_nos = (pos.first_line, pos.last_line);
                log::debug!("Reading data section {}", pos.title);

                let (mut n_columns, recommended, cursor) = inspect_data_section(
                    &lines,
                    pos.first_line,
                    line_nos,
                    &regexp_subs,
                    &opts.ignore_data_comments,
                );
                if recommended != regexp_subs && opts.accept_regexp_sub_recommendations {
                    log::info!(
                        "The read substitutions {:?} have been removed as this file appears to contain hyphens.",
                        defaults::HYPHEN_SUBS
                    );
                    regexp_subs = recommended;
                    // lasio re-inspects without rewinding the file.
                    let (n, _, _) = inspect_data_section(
                        &lines,
                        cursor,
                        line_nos,
                        &regexp_subs,
                        &opts.ignore_data_comments,
                    );
                    n_columns = n;
                }

                let reader_n_columns = if n_columns == -1 {
                    self.curves.len() as i64
                } else {
                    n_columns
                };

                let dtypes = match &opts.dtypes {
                    DTypes::Map(map) => DTypes::List(
                        self.curves
                            .iter()
                            .map(|c| map.get(c.mnemonic()).copied().unwrap_or(DType::Float))
                            .collect(),
                    ),
                    other => other.clone(),
                };

                let params = NormalEngineParams {
                    regexp_subs: &regexp_subs,
                    value_null_subs: &subs.numerical_subs,
                    ignore_data_comments: &opts.ignore_data_comments,
                    n_columns: reader_n_columns,
                    dtypes: &dtypes,
                    delimiter,
                };

                let columns = match engine {
                    Engine::Numpy => match read_data_section_fast(&lines, line_nos) {
                        Some(cols) => cols,
                        None => read_data_section_normal(&lines, line_nos, &params)?,
                    },
                    Engine::Normal => read_data_section_normal(&lines, line_nos, &params)?,
                };

                let n_existing = self.curves.len();
                let mut assigned = vec![false; n_existing];
                let mut curve_length: Option<usize> = None;
                for (curve_idx, mut arr) in columns.into_iter().enumerate() {
                    if subs.version_null && curve_idx != 0 {
                        if let CurveData::Float(v) = &mut arr {
                            if let Some(null) = provisional_null.as_f64() {
                                for x in v.iter_mut() {
                                    if *x == null {
                                        *x = f64::NAN;
                                    }
                                }
                            }
                        }
                    }
                    if curve_length.is_none() || curve_length == Some(0) {
                        curve_length = Some(arr.len());
                    }
                    if curve_idx < self.curves.len() {
                        self.curves[curve_idx].data = arr;
                    } else {
                        log::debug!("Creating new curve");
                        self.curves.append(CurveItem::new("", "", "", "", arr));
                    }
                    if curve_idx < n_existing {
                        assigned[curve_idx] = true;
                    }
                }
                let curve_length = curve_length.unwrap_or(0);
                for (curve_idx, flag) in assigned.iter().enumerate() {
                    if !flag {
                        log::warn!(
                            "Curve #{} '{}' is defined in the ~C section but there is no data in ~A",
                            curve_idx,
                            self.curves[curve_idx].mnemonic()
                        );
                        self.curves[curve_idx].data = CurveData::nan(curve_length);
                    }
                }
            }
        }

        // Index unit.
        let mut index_unit = opts.index_unit.clone();
        if let Some(u) = &index_unit {
            if u.contains('m') {
                index_unit = Some("m".into());
            }
        }
        match index_unit.filter(|u| !u.is_empty()) {
            Some(u) => self.index_unit = Some(u),
            None => {
                let mut check_units: Vec<String> = Vec::new();
                for m in ["STRT", "STOP", "STEP"] {
                    if let Some(item) = self.well.get(m) {
                        check_units.push(item.unit.clone());
                    }
                }
                if let Some(c) = self.curves.at(0) {
                    check_units.push(c.unit.clone());
                }
                let mut matches: Vec<&str> = Vec::new();
                for (name, possibilities) in defaults::DEPTH_UNITS.iter() {
                    for unit in &check_units {
                        let upper = unit.to_uppercase();
                        if possibilities.iter().any(|p| unit == p || upper == *p)
                            && !matches.contains(name)
                        {
                            matches.push(name);
                        }
                    }
                }
                self.index_unit = match matches.len() {
                    1 => Some(matches[0].to_string()),
                    0 => None,
                    _ => {
                        log::warn!("Conflicting index units found: {matches:?}");
                        None
                    }
                };
            }
        }

        if !self.curves.is_empty() {
            self.index_initial = Some(self.curves[0].data.clone());
        }
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Sections
    // -----------------------------------------------------------------------

    /// Section names in order: Version, Well, Curves, Parameter, Other, then
    /// any extra sections (`las.sections.keys()`).
    pub fn section_names(&self) -> Vec<String> {
        let mut v: Vec<String> = ["Version", "Well", "Curves", "Parameter", "Other"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        for (k, _) in &self.extra_sections {
            if !v.contains(k) {
                v.push(k.clone());
            }
        }
        v
    }

    /// A section by name (`las.sections[name]`).
    pub fn section(&self, name: &str) -> Option<SectionRef<'_>> {
        match name {
            "Version" => Some(SectionRef::Header(&self.version)),
            "Well" => Some(SectionRef::Header(&self.well)),
            "Curves" => Some(SectionRef::Curves(&self.curves)),
            "Parameter" => Some(SectionRef::Header(&self.params)),
            "Other" => Some(SectionRef::Text(&self.other)),
            _ => self
                .extra_sections
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, s)| match s {
                    Section::Header(h) => SectionRef::Header(h),
                    Section::Curves(c) => SectionRef::Curves(c),
                    Section::Text(t) => SectionRef::Text(t),
                }),
        }
    }

    /// All sections in order (`las.sections` / `las.header`).
    pub fn sections(&self) -> Vec<(String, SectionRef<'_>)> {
        self.section_names()
            .into_iter()
            .filter_map(|n| self.section(&n).map(|s| (n, s)))
            .collect()
    }

    // -----------------------------------------------------------------------
    // Curve access
    // -----------------------------------------------------------------------

    /// Session mnemonics of the curves (`las.keys()`).
    pub fn keys(&self) -> Vec<String> {
        self.curves.keys()
    }

    /// Data of every curve (`las.values()`).
    pub fn values(&self) -> Vec<&CurveData> {
        self.curves.iter().map(|c| &c.data).collect()
    }

    /// `(mnemonic, data)` pairs (`las.items()`).
    pub fn items(&self) -> Vec<(String, &CurveData)> {
        self.curves
            .iter()
            .map(|c| (c.mnemonic().to_string(), &c.data))
            .collect()
    }

    /// Curves keyed by session mnemonic (`las.curvesdict`).
    pub fn curvesdict(&self) -> HashMap<String, &CurveItem> {
        self.curves
            .iter()
            .map(|c| (c.mnemonic().to_string(), c))
            .collect()
    }

    /// The curve whose session mnemonic equals `mnemonic` exactly
    /// (`las.get_curve`).
    pub fn get_curve(&self, mnemonic: &str) -> Option<&CurveItem> {
        self.curves.iter().find(|c| c.mnemonic() == mnemonic)
    }

    /// Curve data by mnemonic (`las[mnemonic]`); `KeyError` if missing.
    pub fn curve_data(&self, mnemonic: &str) -> Result<&CurveData> {
        if self.curves.iter().any(|c| c.mnemonic() == mnemonic) {
            if let Some(c) = self.curves.get(mnemonic) {
                return Ok(&c.data);
            }
        }
        Err(LasError::Key(format!(
            "{} not found in curves ({:?})",
            mnemonic,
            self.keys()
        )))
    }

    /// Curve data by position (`las[i]`); negative indices count from the end.
    pub fn curve_data_at(&self, index: isize) -> Result<&CurveData> {
        self.curves
            .at(index)
            .map(|c| &c.data)
            .ok_or_else(|| LasError::Index("list index out of range".into()))
    }

    /// `las[key] = data`: update an existing curve's data or append a new
    /// curve.
    pub fn set_curve_data(&mut self, mnemonic: &str, data: impl Into<CurveData>) -> Result<()> {
        if self.keys().iter().any(|k| k == mnemonic) {
            self.update_curve(Some(mnemonic), None, CurveUpdate::data(data))
        } else {
            self.append_curve(mnemonic, data, "", "", "");
            Ok(())
        }
    }

    /// `las[key] = curve_item`: replace or append a curve. The key must equal
    /// the item's mnemonic.
    pub fn set_curve_item(&mut self, key: &str, item: CurveItem) -> Result<()> {
        if key != item.mnemonic() {
            return Err(LasError::Key(format!(
                "key {} does not match value.mnemonic {}",
                key,
                item.mnemonic()
            )));
        }
        if let Some(ix) = self.keys().iter().position(|k| k == key) {
            self.replace_curve_item(ix, item)
        } else {
            self.append_curve_item(item);
            Ok(())
        }
    }

    /// The index (first) curve's data.
    pub fn index(&self) -> Result<&CurveData> {
        self.curves
            .at(0)
            .map(|c| &c.data)
            .ok_or_else(|| LasError::Index("there are no curves".into()))
    }

    fn index_unit_contains(&self, code: &str) -> bool {
        match &self.index_unit {
            Some(u) if !u.is_empty() => u.to_uppercase().contains(&code.to_uppercase()),
            _ => false,
        }
    }

    fn index_floats(&self) -> Result<Vec<f64>> {
        self.index()?
            .to_f64_vec()
            .ok_or_else(|| LasError::Type("index curve is not numeric".into()))
    }

    /// The index converted to metres (`las.depth_m`).
    pub fn depth_m(&self) -> Result<Vec<f64>> {
        if self.index_unit_contains("M") {
            self.index_floats()
        } else if self.index_unit_contains("F") {
            Ok(self
                .index_floats()?
                .into_iter()
                .map(|x| x * 0.3048)
                .collect())
        } else if self.index_unit_contains(".1IN") {
            Ok(self
                .index_floats()?
                .into_iter()
                .map(|x| (x / 120.0) * 0.3048)
                .collect())
        } else {
            Err(LasError::UnknownUnit(
                "Unit of depth index not known".into(),
            ))
        }
    }

    /// The index converted to feet (`las.depth_ft`).
    pub fn depth_ft(&self) -> Result<Vec<f64>> {
        if self.index_unit_contains("M") {
            Ok(self
                .index_floats()?
                .into_iter()
                .map(|x| x / 0.3048)
                .collect())
        } else if self.index_unit_contains("F") {
            self.index_floats()
        } else if self.index_unit_contains(".1IN") {
            Ok(self
                .index_floats()?
                .into_iter()
                .map(|x| x / 120.0)
                .collect())
        } else {
            Err(LasError::UnknownUnit(
                "Unit of depth index not known".into(),
            ))
        }
    }

    /// Append a curve item.
    pub fn append_curve_item(&mut self, item: CurveItem) {
        self.curves.append(item);
    }

    /// Insert a curve item at a position.
    pub fn insert_curve_item(&mut self, ix: usize, item: CurveItem) {
        self.curves.insert(ix, item);
    }

    /// Replace the curve at a position.
    pub fn replace_curve_item(&mut self, ix: usize, item: CurveItem) -> Result<()> {
        self.delete_curve(None, Some(ix))?;
        self.insert_curve_item(ix, item);
        Ok(())
    }

    /// Append a curve.
    pub fn append_curve(
        &mut self,
        mnemonic: &str,
        data: impl Into<CurveData>,
        unit: &str,
        descr: &str,
        value: impl Into<Value>,
    ) {
        let n = self.curves.len();
        self.insert_curve(n, mnemonic, data, unit, descr, value);
    }

    /// Insert a curve.
    pub fn insert_curve(
        &mut self,
        ix: usize,
        mnemonic: &str,
        data: impl Into<CurveData>,
        unit: &str,
        descr: &str,
        value: impl Into<Value>,
    ) {
        let curve = CurveItem::new(mnemonic, unit, value, descr, data);
        self.insert_curve_item(ix, curve);
    }

    /// Delete a curve by position (takes precedence) or session mnemonic.
    pub fn delete_curve(&mut self, mnemonic: Option<&str>, ix: Option<usize>) -> Result<CurveItem> {
        let ix = match ix {
            Some(i) => i,
            None => {
                let m = mnemonic.ok_or_else(|| LasError::Value("no curve specified".into()))?;
                self.keys()
                    .iter()
                    .position(|k| k == m)
                    .ok_or_else(|| LasError::Value(format!("{m:?} is not in list")))?
            }
        };
        self.curves.remove_at(ix as isize)
    }

    /// Update a curve's data and/or header fields, selected by position
    /// (takes precedence) or session mnemonic.
    pub fn update_curve(
        &mut self,
        mnemonic: Option<&str>,
        ix: Option<usize>,
        update: CurveUpdate,
    ) -> Result<()> {
        let ix = match ix {
            Some(i) => i,
            None => {
                let m = mnemonic.ok_or_else(|| LasError::Value("no curve specified".into()))?;
                self.keys()
                    .iter()
                    .position(|k| k == m)
                    .ok_or_else(|| LasError::Value(format!("{m:?} is not in list")))?
            }
        };
        let curve = self
            .curves
            .at_mut(ix as isize)
            .ok_or_else(|| LasError::Index("list index out of range".into()))?;
        if let Some(d) = update.data {
            curve.data = d;
        }
        if let Some(u) = update.unit {
            curve.unit = u;
        }
        if let Some(d) = update.descr {
            curve.descr = d;
        }
        if let Some(v) = update.value {
            curve.value = v;
        }
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Data
    // -----------------------------------------------------------------------

    /// All curve data as a 2-D array (`las.data`). Fails if there are no
    /// curves or the curves have different lengths (numpy `ValueError`).
    pub fn data(&self) -> Result<DataArray> {
        let cols: Vec<&CurveData> = self.curves.iter().map(|c| &c.data).collect();
        if cols.is_empty() {
            return Err(LasError::Value(
                "need at least one array to concatenate".into(),
            ));
        }
        DataArray::from_columns(&cols).ok_or_else(|| {
            LasError::Value("all the input array dimensions must match exactly".into())
        })
    }

    /// Set the data from columns (`las.set_data`, column-major).
    ///
    /// Extra columns create unnamed curves; `names` renames curves (missing
    /// names become blank → `UNKNOWN`). With `truncate`, columns beyond the
    /// existing curves are dropped (lasio's implementation of this flag is
    /// broken; this is the documented intent).
    pub fn set_data(
        &mut self,
        columns: Vec<CurveData>,
        names: Option<Vec<String>>,
        truncate: bool,
    ) -> Result<()> {
        let mut columns = columns;
        if truncate {
            columns.truncate(self.curves.len());
        }
        let nrows = columns.first().map(|c| c.len()).unwrap_or(0);
        let size = nrows * columns.len();
        if columns.iter().any(|c| c.len() != nrows) {
            return Err(LasError::Value("columns have different lengths".into()));
        }
        while size > 0 && columns.len() > self.curves.len() {
            self.curves
                .append(CurveItem::new("", "", "", "", CurveData::default()));
        }
        let names: Vec<String> = match names {
            Some(n) if !n.is_empty() => {
                let mut n = n;
                while self.curves.len() > n.len() {
                    n.push(String::new());
                }
                n
            }
            _ => self
                .curves
                .iter()
                .map(|c| c.original_mnemonic().to_string())
                .collect(),
        };
        if size > 0 {
            if columns.len() < self.curves.len() {
                return Err(LasError::Index(format!(
                    "data has {} columns but there are {} curves",
                    columns.len(),
                    self.curves.len()
                )));
            }
            for (i, col) in columns.into_iter().enumerate().take(self.curves.len()) {
                let curve = &mut self.curves[i];
                curve.set_mnemonic(names[i].clone());
                curve.data = col;
            }
        }
        self.curves.assign_duplicate_suffixes(None);
        Ok(())
    }

    /// Set the data from rows of floats (`las.set_data(array)`).
    pub fn set_data_rows(
        &mut self,
        rows: &[Vec<f64>],
        names: Option<Vec<String>>,
        truncate: bool,
    ) -> Result<()> {
        let ncols = rows.first().map(|r| r.len()).unwrap_or(0);
        if rows.iter().any(|r| r.len() != ncols) {
            return Err(LasError::Value("ragged rows".into()));
        }
        let columns = (0..ncols)
            .map(|c| CurveData::Float(rows.iter().map(|r| r[c]).collect()))
            .collect();
        self.set_data(columns, names, truncate)
    }

    /// Set the data from a [`DataFrame`]: the index becomes the first curve
    /// and the column names become the curve mnemonics
    /// (`las.set_data_from_df`).
    pub fn set_data_from_df(&mut self, df: &DataFrame) -> Result<()> {
        let mut columns = vec![df.index.clone()];
        columns.extend(df.data.iter().cloned());
        let mut names = vec![df.index_name.clone()];
        names.extend(df.columns.iter().cloned());
        self.set_data(columns, Some(names), false)
    }

    /// The data as a polars `DataFrame` with the index (first curve) as the
    /// first column (needs the `polars` cargo feature). Equivalent to
    /// `self.df(false)?.to_polars()`.
    #[cfg(feature = "polars")]
    pub fn to_polars(&self) -> Result<polars::prelude::DataFrame> {
        self.df(false)?.to_polars()
    }

    /// The data as a [`DataFrame`] indexed by the first curve (`las.df()`).
    /// With `include_units`, column names are `"MNEM (unit)"` using the
    /// original mnemonics.
    pub fn df(&self, include_units: bool) -> Result<DataFrame> {
        let arr = self.data()?;
        let names: Vec<String> = self
            .curves
            .iter()
            .map(|c| {
                let unit = if include_units && !c.unit.is_empty() {
                    format!(" ({})", c.unit)
                } else {
                    String::new()
                };
                let m = if include_units {
                    c.original_mnemonic()
                } else {
                    c.mnemonic()
                };
                format!("{m}{unit}")
            })
            .collect();
        let mut cols: Vec<CurveData> = (0..arr.ncols).map(|c| arr.column(c)).collect();
        for col in cols.iter_mut() {
            if col.dtype() == DType::Str {
                if let Some(v) = col.to_f64_vec() {
                    *col = CurveData::Float(v);
                }
            }
        }
        let index = cols.remove(0);
        let mut names = names;
        let index_name = names.remove(0);
        Ok(DataFrame {
            index_name,
            index,
            columns: names,
            data: cols,
        })
    }

    /// Stack multi-channel curves into rows (`las.stack_curves`): either a
    /// mnemonic prefix or an explicit list. With `sort_curves`, channels are
    /// naturally sorted (`CBP2` before `CBP10`).
    pub fn stack_curves(
        &self,
        spec: impl Into<StackSpec>,
        sort_curves: bool,
    ) -> Result<Vec<Vec<f64>>> {
        let spec = spec.into();
        let empty = match &spec {
            StackSpec::Stub(s) => s.is_empty(),
            StackSpec::List(l) => l.is_empty() || l.iter().any(|s| s.is_empty()),
        };
        if empty {
            return Err(LasError::Value(
                "`mnemonic` must not contain empty element".into(),
            ));
        }
        let keys = self.curves.keys();
        let mut channels: Vec<String> = match spec {
            StackSpec::Stub(stub) => {
                let found: Vec<String> = keys
                    .iter()
                    .filter(|k| k.starts_with(&stub))
                    .cloned()
                    .collect();
                if found.is_empty() {
                    vec![stub]
                } else {
                    found
                }
            }
            StackSpec::List(l) => l,
        };
        let mut missing: Vec<String> = Vec::new();
        for c in &channels {
            if !keys.contains(c) && !missing.contains(c) {
                missing.push(c.clone());
            }
        }
        if !missing.is_empty() {
            return Err(LasError::Key(format!(
                "{} not found in LAS curves.",
                missing.join(", ")
            )));
        }
        if sort_curves {
            channels.sort_by_key(|c| natural_key(c));
        }
        let cols: Vec<Vec<f64>> = channels
            .iter()
            .map(|c| {
                let ix = keys.iter().position(|k| k == c).expect("checked");
                self.curves[ix]
                    .data
                    .to_f64_vec()
                    .ok_or_else(|| LasError::Type(format!("curve {c} is not numeric")))
            })
            .collect::<Result<_>>()?;
        let nrows = cols.first().map(|c| c.len()).unwrap_or(0);
        if cols.iter().any(|c| c.len() != nrows) {
            return Err(LasError::Value("curves have different lengths".into()));
        }
        Ok((0..nrows)
            .map(|r| cols.iter().map(|c| c[r]).collect())
            .collect())
    }

    // -----------------------------------------------------------------------
    // Header helpers used by the writer
    // -----------------------------------------------------------------------

    /// Set STRT/STOP/STEP in ~Well (`update_start_stop_step`). Values left as
    /// `None` are computed from the index curve with `fmt` (e.g. `"%.5f"`).
    pub fn update_start_stop_step(
        &mut self,
        strt: Option<Value>,
        stop: Option<Value>,
        step: Option<Value>,
        fmt: &str,
    ) -> Result<()> {
        let mut strt = strt.unwrap_or(Value::None);
        let mut stop = stop.unwrap_or(Value::None);
        let mut step = step.unwrap_or(Value::None);
        if let Some(index) = self.curves.at(0).map(|c| c.data.clone()) {
            let fmt_elem = |v: DataValue| -> Result<Value> {
                let arg = match &v {
                    DataValue::Float(f) => crate::pyfmt::FmtArg::Float(*f),
                    DataValue::Int(i) => crate::pyfmt::FmtArg::Int(*i),
                    DataValue::Str(s) => crate::pyfmt::FmtArg::Str(s),
                };
                Ok(Value::Str(crate::pyfmt::percent_format(fmt, arg)?))
            };
            // Mirrors lasio: an IndexError part-way through stops the updates.
            'outer: {
                if strt == Value::None {
                    match index.get(0) {
                        Some(v) => strt = fmt_elem(v)?,
                        None => break 'outer,
                    }
                }
                if stop == Value::None {
                    match index.get(-1) {
                        Some(v) => stop = fmt_elem(v)?,
                        None => break 'outer,
                    }
                }
                if step == Value::None && !stop.py_eq(&strt) {
                    let (a, b) = match (index.get(0), index.get(1)) {
                        (Some(a), Some(b)) => (a, b),
                        _ => break 'outer,
                    };
                    let diff = match (a, b) {
                        (DataValue::Int(a), DataValue::Int(b)) => DataValue::Int(b - a),
                        (a, b) => match (a.as_f64(), b.as_f64()) {
                            (Some(a), Some(b)) => DataValue::Float(b - a),
                            _ => {
                                return Err(LasError::Type(
                                    "unsupported operand type(s) for -: 'str' and 'str'".into(),
                                ))
                            }
                        },
                    };
                    step = fmt_elem(diff)?;
                }
            }
        }
        self.well.try_get_mut("STRT")?.value = strt;
        self.well.try_get_mut("STOP")?.value = stop;
        self.well.try_get_mut("STEP")?.value = step;
        Ok(())
    }

    /// Align the STRT/STOP/STEP units with the index curve's unit
    /// (`update_units_from_index_curve`).
    pub fn update_units_from_index_curve(&mut self) -> Result<()> {
        let unit = match self.curves.at(0) {
            Some(c) if !c.unit.is_empty() => c.unit.clone(),
            _ => self.well.try_get("STRT")?.unit.clone(),
        };
        self.well.try_get_mut("STRT")?.unit = unit.clone();
        self.well.try_get_mut("STOP")?.unit = unit.clone();
        self.well.try_get_mut("STEP")?.unit = unit.clone();
        if let Some(c) = self.curves.at_mut(0) {
            c.unit = unit;
        }
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Output
    // -----------------------------------------------------------------------

    /// Write the file in LAS 1.2/2.0 format (`las.write`). Like lasio this
    /// updates STRT/STOP/STEP and units in `self` and may replace the WRAP
    /// item.
    pub fn write<W: std::io::Write>(&mut self, out: &mut W, opts: &WriteOptions) -> Result<()> {
        writer::write(self, out, opts)
    }

    /// Write to a string.
    pub fn write_string(&mut self, opts: &WriteOptions) -> Result<String> {
        let mut buf: Vec<u8> = Vec::new();
        self.write(&mut buf, opts)?;
        String::from_utf8(buf).map_err(|e| LasError::Encoding(e.to_string()))
    }

    /// Write to a file path (UTF-8, `\n` line endings).
    pub fn write_to_path<P: AsRef<Path>>(&mut self, path: P, opts: &WriteOptions) -> Result<()> {
        let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
        self.write(&mut f, opts)?;
        std::io::Write::flush(&mut f)?;
        Ok(())
    }

    /// Export to CSV (`las.to_csv`).
    pub fn to_csv<W: std::io::Write>(&self, out: &mut W, opts: &CsvOptions) -> Result<()> {
        let mnemonics: Option<Vec<String>> = match &opts.mnemonics {
            CsvHeader::Auto => Some(
                self.curves
                    .iter()
                    .map(|c| c.original_mnemonic().to_string())
                    .collect(),
            ),
            CsvHeader::Custom(v) if !v.is_empty() => Some(v.clone()),
            _ => None,
        };
        let units: Option<Vec<String>> = match &opts.units {
            CsvHeader::Auto => Some(self.curves.iter().map(|c| c.unit.clone()).collect()),
            CsvHeader::Custom(v) if !v.is_empty() => Some(v.clone()),
            _ => None,
        };
        let units_truthy = units.as_ref().map(|u| !u.is_empty()).unwrap_or(false);
        let term = &opts.lineterminator;
        let mut write_row = |fields: Vec<String>| -> Result<()> {
            let row: Vec<String> = fields
                .iter()
                .map(|f| csv_quote(f, opts.delimiter))
                .collect();
            out.write_all(row.join(&opts.delimiter.to_string()).as_bytes())?;
            out.write_all(term.as_bytes())?;
            Ok(())
        };
        if let Some(m) = mnemonics {
            let m = match (opts.units_loc, &units) {
                (UnitsLoc::Brackets | UnitsLoc::Parentheses, Some(u)) if units_truthy => {
                    let (l, r) = if opts.units_loc == UnitsLoc::Brackets {
                        ('[', ']')
                    } else {
                        ('(', ')')
                    };
                    m.iter()
                        .zip(u.iter())
                        .map(|(m, u)| format!("{m} {l}{u}{r}"))
                        .collect()
                }
                _ => m,
            };
            write_row(m)?;
        }
        if let Some(u) = units {
            if units_truthy && opts.units_loc == UnitsLoc::Line {
                write_row(u)?;
            }
        }
        if let Ok(arr) = self.data() {
            for r in 0..arr.nrows {
                write_row(arr.row(r).iter().map(|v| v.to_string()).collect())?;
            }
        }
        Ok(())
    }

    /// Export to a CSV file.
    pub fn to_csv_path<P: AsRef<Path>>(&self, path: P, opts: &CsvOptions) -> Result<()> {
        let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
        self.to_csv(&mut f, opts)?;
        std::io::Write::flush(&mut f)?;
        Ok(())
    }

    /// The JSON structure produced by `lasio.JSONEncoder`.
    pub fn to_json_value(&self) -> Json {
        let mut metadata: Vec<(String, Json)> = Vec::new();
        for (name, section) in self.sections() {
            Json::insert(&mut metadata, name, section.json());
        }
        let mut data: Vec<(String, Json)> = Vec::new();
        for c in self.curves.iter() {
            Json::insert(
                &mut data,
                c.mnemonic().to_string(),
                curve_data_json(&c.data, true),
            );
        }
        Json::Object(vec![
            ("metadata".into(), Json::Object(metadata)),
            ("data".into(), Json::Object(data)),
        ])
    }

    /// JSON export (`las.json` / `json.dumps(las, cls=lasio.JSONEncoder)`).
    pub fn to_json(&self) -> String {
        self.to_json_value().dumps(false)
    }

    /// JSON export with keys sorted (`sort_keys=True`).
    pub fn to_json_sorted(&self) -> String {
        self.to_json_value().dumps(true)
    }

    /// A short human-readable summary (used by the CLI).
    pub fn summary(&self) -> String {
        let mut s = String::new();
        let vers = self
            .version
            .get("VERS")
            .map(|i| i.value.to_string())
            .unwrap_or_else(|| "?".into());
        let wrap = self
            .version
            .get("WRAP")
            .map(|i| i.value.to_string())
            .unwrap_or_else(|| "?".into());
        s.push_str(&format!("LAS version: {vers}  WRAP: {wrap}\n"));
        if let Some(e) = &self.encoding {
            s.push_str(&format!("Encoding: {e}\n"));
        }
        s.push_str(&format!(
            "Index unit: {}\n",
            self.index_unit.as_deref().unwrap_or("unknown")
        ));
        for m in ["STRT", "STOP", "STEP", "NULL", "WELL", "COMP", "UWI", "API"] {
            if let Some(i) = self.well.get(m) {
                s.push_str(&format!("{:<5} {} {}\n", m, i.value, i.unit));
            }
        }
        let n = self.curves.at(0).map(|c| c.data.len()).unwrap_or(0);
        s.push_str(&format!("Curves: {}  Samples: {}\n", self.curves.len(), n));
        for c in self.curves.iter() {
            let (min, max) = match c.data.as_f64_slice() {
                Some(v) => {
                    let finite: Vec<f64> = v.iter().copied().filter(|x| x.is_finite()).collect();
                    if finite.is_empty() {
                        ("-".to_string(), "-".to_string())
                    } else {
                        (
                            float_repr(finite.iter().copied().fold(f64::INFINITY, f64::min)),
                            float_repr(finite.iter().copied().fold(f64::NEG_INFINITY, f64::max)),
                        )
                    }
                }
                None => ("-".to_string(), "-".to_string()),
            };
            s.push_str(&format!(
                "  {:<12} {:<8} {:<6?} min={} max={}  {}\n",
                c.mnemonic(),
                c.unit,
                c.data.dtype(),
                min,
                max,
                py_strip(&c.descr)
            ));
        }
        let extra: Vec<&str> = self
            .extra_sections
            .iter()
            .map(|(k, _)| k.as_str())
            .collect();
        if !extra.is_empty() {
            s.push_str(&format!("Other sections: {}\n", extra.join(", ")));
        }
        s
    }
}

impl std::ops::Index<&str> for LasFile {
    type Output = CurveData;
    /// `las["DT"]`; panics like a Python `KeyError` if missing. Use
    /// [`LasFile::curve_data`] for a fallible look-up.
    fn index(&self, key: &str) -> &CurveData {
        match self.curve_data(key) {
            Ok(d) => d,
            Err(e) => panic!("{e}"),
        }
    }
}

impl std::ops::Index<usize> for LasFile {
    type Output = CurveData;
    fn index(&self, i: usize) -> &CurveData {
        &self.curves[i].data
    }
}

/// Partial update for [`LasFile::update_curve`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CurveUpdate {
    /// New data.
    pub data: Option<CurveData>,
    /// New unit.
    pub unit: Option<String>,
    /// New description.
    pub descr: Option<String>,
    /// New value.
    pub value: Option<Value>,
}

impl CurveUpdate {
    /// Only update the data.
    pub fn data(d: impl Into<CurveData>) -> Self {
        CurveUpdate {
            data: Some(d.into()),
            ..Default::default()
        }
    }
}

fn csv_quote(field: &str, delimiter: char) -> String {
    if field.contains(delimiter)
        || field.contains('"')
        || field.contains('\n')
        || field.contains('\r')
    {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum NatPart {
    Text(String),
    Num(String), // digits without leading zeros, compared by (len, text)
}

fn natural_key(s: &str) -> Vec<(u8, usize, NatPart)> {
    // re.split(r"(\d+)", x) → alternating text/number parts, text first.
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut in_digits = false;
    for c in s.chars() {
        let d = c.is_ascii_digit();
        if d != in_digits {
            parts.push((in_digits, std::mem::take(&mut cur)));
            in_digits = d;
        }
        cur.push(c);
    }
    parts.push((in_digits, cur));
    parts
        .into_iter()
        .map(|(digits, p)| {
            if digits {
                let trimmed = p.trim_start_matches('0').to_string();
                (1u8, trimmed.len(), NatPart::Num(trimmed))
            } else {
                (0u8, 0, NatPart::Text(p))
            }
        })
        .collect()
}
