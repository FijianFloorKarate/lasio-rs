//! Header items, curve items and ordered sections (`lasio.las_items`).
//!
//! Every item has three mnemonics, as in lasio:
//!
//! * `original_mnemonic` — exactly what was read (or set by the user); this
//!   is what gets written back to disk.
//! * `useful_mnemonic` — `original_mnemonic`, or `"UNKNOWN"` if it is blank.
//! * `mnemonic` — the *session* mnemonic: `useful_mnemonic` plus a `:1`,
//!   `:2`… suffix when a section contains duplicates.

use std::fmt;
use std::ops::{Index, IndexMut};

use crate::error::{LasError, Result};
use crate::json::{curve_data_json, Json};
use crate::pyfmt::{ljust, py_len, py_strip};
use crate::value::{CurveData, Value};

/// Behaviour shared by [`HeaderItem`] and [`CurveItem`], used by
/// [`SectionItems`].
pub trait SectionItem: Clone {
    /// The session mnemonic (unique within a section).
    fn mnemonic(&self) -> &str;
    /// The mnemonic as read from / written to the file.
    fn original_mnemonic(&self) -> &str;
    /// `original_mnemonic`, or `"UNKNOWN"` when blank.
    fn useful_mnemonic(&self) -> &str {
        if py_strip(self.original_mnemonic()).is_empty() {
            "UNKNOWN"
        } else {
            self.original_mnemonic()
        }
    }
    /// Set only the session mnemonic (used for duplicate suffixes).
    fn set_session_mnemonic_only(&mut self, value: String);
    /// Unit string.
    fn unit(&self) -> &str;
    /// Value.
    fn value(&self) -> &Value;
    /// Description.
    fn descr(&self) -> &str;
    /// Build a new item for `SectionItems::get_or_default` when `mnemonic`
    /// is missing (`first` is the first item of the section, if any).
    fn make_default(mnemonic: &str, default: &str, first: Option<&Self>) -> Self;
    /// Copy of `template` under a new mnemonic.
    fn copy_with_mnemonic(template: &Self, mnemonic: &str) -> Self;
    /// JSON representation (`item.json`).
    fn json(&self) -> String;
}

/// A LAS header line: `MNEM.UNIT  VALUE : DESCRIPTION`.
#[derive(Debug, Clone, PartialEq)]
pub struct HeaderItem {
    original_mnemonic: String,
    mnemonic: String,
    /// Unit (no whitespace in standard files).
    pub unit: String,
    /// Value.
    pub value: Value,
    /// Description.
    pub descr: String,
}

fn useful(original: &str) -> String {
    if py_strip(original).is_empty() {
        "UNKNOWN".to_string()
    } else {
        original.to_string()
    }
}

impl HeaderItem {
    /// Create a header item (`HeaderItem(mnemonic, unit, value, descr)`).
    pub fn new(
        mnemonic: impl Into<String>,
        unit: impl Into<String>,
        value: impl Into<Value>,
        descr: impl Into<String>,
    ) -> Self {
        let original: String = mnemonic.into();
        HeaderItem {
            mnemonic: useful(&original),
            original_mnemonic: original,
            unit: unit.into(),
            value: value.into(),
            descr: descr.into(),
        }
    }

    /// Session mnemonic.
    pub fn mnemonic(&self) -> &str {
        &self.mnemonic
    }

    /// Original mnemonic.
    pub fn original_mnemonic(&self) -> &str {
        &self.original_mnemonic
    }

    /// `original_mnemonic` or `"UNKNOWN"`.
    pub fn useful_mnemonic(&self) -> &str {
        SectionItem::useful_mnemonic(self)
    }

    /// Rename the item (`item.mnemonic = value` in lasio): sets the original
    /// mnemonic and resets the session mnemonic to the useful mnemonic.
    pub fn set_mnemonic(&mut self, value: impl Into<String>) {
        self.original_mnemonic = value.into();
        self.mnemonic = useful(&self.original_mnemonic);
    }

    /// Set only the session mnemonic.
    pub fn set_session_mnemonic_only(&mut self, value: impl Into<String>) {
        self.mnemonic = value.into();
    }

    /// Dictionary-style access by field name (`item["unit"]`).
    pub fn field(&self, key: &str) -> Result<Value> {
        field_of(
            key,
            &self.mnemonic,
            &self.original_mnemonic,
            &self.unit,
            &self.value,
            &self.descr,
        )
    }

    /// lasio's `repr()`: `HeaderItem(mnemonic="…", unit="…", value="…",
    /// descr="…")`, shortened to at most 80 characters.
    pub fn repr(&self) -> String {
        let mut result = format!(
            "HeaderItem(mnemonic=\"{}\", unit=\"{}\", value=\"{}\", descr=\"{}\")",
            self.mnemonic, self.unit, self.value, self.descr
        );
        while py_len(&result) > 80 {
            // result = result[:-3] + result[-2:]
            let chars: Vec<char> = result.chars().collect();
            let n = chars.len();
            result = chars[..n - 3].iter().chain(chars[n - 2..].iter()).collect();
        }
        result
    }

    /// JSON representation (`item.json`).
    pub fn json(&self) -> String {
        Json::Object(vec![
            ("_type".into(), Json::Str("HeaderItem".into())),
            ("mnemonic".into(), Json::Str(self.original_mnemonic.clone())),
            ("unit".into(), Json::Str(self.unit.clone())),
            ("value".into(), Json::from(&self.value)),
            ("descr".into(), Json::Str(self.descr.clone())),
        ])
        .dumps(false)
    }
}

fn field_of(
    key: &str,
    mnemonic: &str,
    original: &str,
    unit: &str,
    value: &Value,
    descr: &str,
) -> Result<Value> {
    Ok(match key {
        "mnemonic" => Value::Str(mnemonic.to_string()),
        "original_mnemonic" => Value::Str(original.to_string()),
        "useful_mnemonic" => Value::Str(useful(original)),
        "unit" => Value::Str(unit.to_string()),
        "value" => value.clone(),
        "descr" => Value::Str(descr.to_string()),
        _ => {
            return Err(LasError::Key(format!(
                "CurveItem only has restricted items (not {key})"
            )))
        }
    })
}

impl fmt::Display for HeaderItem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.repr())
    }
}

impl SectionItem for HeaderItem {
    fn mnemonic(&self) -> &str {
        &self.mnemonic
    }
    fn original_mnemonic(&self) -> &str {
        &self.original_mnemonic
    }
    fn set_session_mnemonic_only(&mut self, value: String) {
        self.mnemonic = value;
    }
    fn unit(&self) -> &str {
        &self.unit
    }
    fn value(&self) -> &Value {
        &self.value
    }
    fn descr(&self) -> &str {
        &self.descr
    }
    fn make_default(mnemonic: &str, default: &str, _first: Option<&Self>) -> Self {
        HeaderItem::new(mnemonic, "", default, "")
    }
    fn copy_with_mnemonic(t: &Self, mnemonic: &str) -> Self {
        HeaderItem::new(mnemonic, t.unit.clone(), t.value.clone(), t.descr.clone())
    }
    fn json(&self) -> String {
        HeaderItem::json(self)
    }
}

/// A curve definition from the ~Curve section, plus its data.
#[derive(Debug, Clone, PartialEq)]
pub struct CurveItem {
    original_mnemonic: String,
    mnemonic: String,
    /// Unit.
    pub unit: String,
    /// Value (the API code in LAS 1.2/2.0).
    pub value: Value,
    /// Description.
    pub descr: String,
    /// The curve's data.
    pub data: CurveData,
}

impl CurveItem {
    /// Create a curve item (`CurveItem(mnemonic, unit, value, descr, data)`).
    pub fn new(
        mnemonic: impl Into<String>,
        unit: impl Into<String>,
        value: impl Into<Value>,
        descr: impl Into<String>,
        data: impl Into<CurveData>,
    ) -> Self {
        let original: String = mnemonic.into();
        CurveItem {
            mnemonic: useful(&original),
            original_mnemonic: original,
            unit: unit.into(),
            value: value.into(),
            descr: descr.into(),
            data: data.into(),
        }
    }

    /// A curve with only a mnemonic and data.
    pub fn with_data(mnemonic: impl Into<String>, data: impl Into<CurveData>) -> Self {
        CurveItem::new(mnemonic, "", "", "", data)
    }

    /// Session mnemonic.
    pub fn mnemonic(&self) -> &str {
        &self.mnemonic
    }

    /// Original mnemonic.
    pub fn original_mnemonic(&self) -> &str {
        &self.original_mnemonic
    }

    /// `original_mnemonic` or `"UNKNOWN"`.
    pub fn useful_mnemonic(&self) -> &str {
        SectionItem::useful_mnemonic(self)
    }

    /// Rename the curve (see [`HeaderItem::set_mnemonic`]).
    pub fn set_mnemonic(&mut self, value: impl Into<String>) {
        self.original_mnemonic = value.into();
        self.mnemonic = useful(&self.original_mnemonic);
    }

    /// Set only the session mnemonic.
    pub fn set_session_mnemonic_only(&mut self, value: impl Into<String>) {
        self.mnemonic = value.into();
    }

    /// Equivalent to `value` (`CurveItem.API_code`).
    pub fn api_code(&self) -> &Value {
        &self.value
    }

    /// Dictionary-style access by field name.
    pub fn field(&self, key: &str) -> Result<Value> {
        field_of(
            key,
            &self.mnemonic,
            &self.original_mnemonic,
            &self.unit,
            &self.value,
            &self.descr,
        )
    }

    /// lasio's `repr()` for a curve.
    pub fn repr(&self) -> String {
        format!(
            "CurveItem(mnemonic=\"{}\", unit=\"{}\", value=\"{}\", descr=\"{}\", original_mnemonic=\"{}\", data.shape=({},))",
            self.mnemonic,
            self.unit,
            self.value,
            self.descr,
            self.original_mnemonic,
            self.data.len()
        )
    }

    /// JSON representation (`curve.json`), including the data.
    pub fn json(&self) -> String {
        Json::Object(vec![
            ("_type".into(), Json::Str("CurveItem".into())),
            ("mnemonic".into(), Json::Str(self.original_mnemonic.clone())),
            ("unit".into(), Json::Str(self.unit.clone())),
            ("value".into(), Json::from(&self.value)),
            ("descr".into(), Json::Str(self.descr.clone())),
            ("data".into(), curve_data_json(&self.data, false)),
        ])
        .dumps(false)
    }

    pub(crate) fn from_header_item(h: HeaderItem) -> CurveItem {
        CurveItem {
            original_mnemonic: h.original_mnemonic,
            mnemonic: h.mnemonic,
            unit: h.unit,
            value: h.value,
            descr: h.descr,
            data: CurveData::default(),
        }
    }
}

impl fmt::Display for CurveItem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.repr())
    }
}

impl SectionItem for CurveItem {
    fn mnemonic(&self) -> &str {
        &self.mnemonic
    }
    fn original_mnemonic(&self) -> &str {
        &self.original_mnemonic
    }
    fn set_session_mnemonic_only(&mut self, value: String) {
        self.mnemonic = value;
    }
    fn unit(&self) -> &str {
        &self.unit
    }
    fn value(&self) -> &Value {
        &self.value
    }
    fn descr(&self) -> &str {
        &self.descr
    }
    fn make_default(mnemonic: &str, default: &str, first: Option<&Self>) -> Self {
        let n = first.map(|c| c.data.len()).unwrap_or(0);
        CurveItem::new(mnemonic, "", "", default, CurveData::nan(n))
    }
    fn copy_with_mnemonic(t: &Self, mnemonic: &str) -> Self {
        CurveItem::new(
            mnemonic,
            t.unit.clone(),
            t.value.clone(),
            t.descr.clone(),
            t.data.clone(),
        )
    }
    fn json(&self) -> String {
        CurveItem::json(self)
    }
}

/// An ordered LAS section (`lasio.SectionItems`): a list of items with
/// mnemonic-based access.
///
/// When `mnemonic_transforms` is true (sections read with
/// `mnemonic_case = Upper/Lower`), mnemonic look-ups are case-insensitive.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionItems<T> {
    items: Vec<T>,
    /// Case-insensitive mnemonic comparison.
    pub mnemonic_transforms: bool,
}

impl<T> Default for SectionItems<T> {
    fn default() -> Self {
        SectionItems {
            items: Vec::new(),
            mnemonic_transforms: false,
        }
    }
}

impl<T: SectionItem> SectionItems<T> {
    /// An empty section.
    pub fn new() -> Self {
        Self::default()
    }

    /// A section from a list of items. Like lasio's constructor this does
    /// *not* assign duplicate suffixes.
    pub fn from_items(items: Vec<T>) -> Self {
        SectionItems {
            items,
            mnemonic_transforms: false,
        }
    }

    /// Number of items.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// True if empty.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Iterate over items.
    pub fn iter(&self) -> std::slice::Iter<'_, T> {
        self.items.iter()
    }

    /// Iterate mutably over items.
    pub fn iter_mut(&mut self) -> std::slice::IterMut<'_, T> {
        self.items.iter_mut()
    }

    /// The items as a slice (`values()` in lasio).
    pub fn values(&self) -> &[T] {
        &self.items
    }

    /// Consume into the inner vector.
    pub fn into_vec(self) -> Vec<T> {
        self.items
    }

    /// Session mnemonics of all items.
    pub fn keys(&self) -> Vec<String> {
        self.items
            .iter()
            .map(|i| i.mnemonic().to_string())
            .collect()
    }

    /// `(mnemonic, item)` pairs.
    pub fn items(&self) -> Vec<(String, &T)> {
        self.items
            .iter()
            .map(|i| (i.mnemonic().to_string(), i))
            .collect()
    }

    /// Compare two mnemonics honouring `mnemonic_transforms`.
    pub fn mnemonic_compare(&self, one: &str, two: &str) -> bool {
        if self.mnemonic_transforms {
            one.to_uppercase() == two.to_uppercase()
        } else {
            one == two
        }
    }

    /// True if an item with this (session) mnemonic exists.
    pub fn contains(&self, mnemonic: &str) -> bool {
        self.items
            .iter()
            .any(|i| self.mnemonic_compare(mnemonic, i.mnemonic()))
    }

    /// Position of the item with this mnemonic.
    pub fn position(&self, mnemonic: &str) -> Option<usize> {
        self.items
            .iter()
            .position(|i| self.mnemonic_compare(i.mnemonic(), mnemonic))
    }

    /// Item by mnemonic.
    pub fn get(&self, mnemonic: &str) -> Option<&T> {
        self.position(mnemonic).map(|i| &self.items[i])
    }

    /// Mutable item by mnemonic.
    pub fn get_mut(&mut self, mnemonic: &str) -> Option<&mut T> {
        self.position(mnemonic).map(move |i| &mut self.items[i])
    }

    /// Item by mnemonic, or a `KeyError`-style error.
    pub fn try_get(&self, mnemonic: &str) -> Result<&T> {
        self.get(mnemonic)
            .ok_or_else(|| LasError::Key(format!("{} not in {:?}", mnemonic, self.keys())))
    }

    /// Mutable item by mnemonic, or a `KeyError`-style error.
    pub fn try_get_mut(&mut self, mnemonic: &str) -> Result<&mut T> {
        let keys = self.keys();
        self.get_mut(mnemonic)
            .ok_or_else(|| LasError::Key(format!("{mnemonic} not in {keys:?}")))
    }

    /// Item by position; negative indices count from the end.
    pub fn at(&self, index: isize) -> Option<&T> {
        let n = self.items.len() as isize;
        let i = if index < 0 { n + index } else { index };
        if i < 0 || i >= n {
            None
        } else {
            self.items.get(i as usize)
        }
    }

    /// Mutable item by position; negative indices count from the end.
    pub fn at_mut(&mut self, index: isize) -> Option<&mut T> {
        let n = self.items.len() as isize;
        let i = if index < 0 { n + index } else { index };
        if i < 0 || i >= n {
            None
        } else {
            self.items.get_mut(i as usize)
        }
    }

    /// A new section holding a copy of `items[range]` (`section[1:4]`).
    pub fn slice(&self, range: std::ops::Range<usize>) -> SectionItems<T> {
        let end = range.end.min(self.items.len());
        let start = range.start.min(end);
        SectionItems::from_items(self.items[start..end].to_vec())
    }

    /// `section.get(mnemonic, default)`: the existing item (cloned) or a new
    /// item. For header sections the default string becomes the new item's
    /// value; for curve sections it becomes the description, and the data
    /// is NaN-filled to the length of the first curve.
    pub fn get_or_default(&self, mnemonic: &str, default: &str) -> T {
        match self.get(mnemonic) {
            Some(item) => item.clone(),
            None => T::make_default(mnemonic, default, self.items.first()),
        }
    }

    /// `section.get(mnemonic, default=item)`: the existing item or a copy of
    /// `default` renamed to `mnemonic`.
    pub fn get_or_item(&self, mnemonic: &str, default: &T) -> T {
        match self.get(mnemonic) {
            Some(item) => item.clone(),
            None => T::copy_with_mnemonic(default, mnemonic),
        }
    }

    /// `section.get(mnemonic, default, add=True)`: return the existing item
    /// or append a new default item and return it.
    pub fn get_or_insert(&mut self, mnemonic: &str, default: &str) -> &mut T {
        if let Some(i) = self.position(mnemonic) {
            return &mut self.items[i];
        }
        let item = T::make_default(mnemonic, default, self.items.first());
        self.append(item);
        let last = self.items.len() - 1;
        &mut self.items[last]
    }

    /// Delete the item with this mnemonic (`del section[mnemonic]`).
    pub fn remove(&mut self, mnemonic: &str) -> Result<T> {
        match self.position(mnemonic) {
            Some(i) => Ok(self.items.remove(i)),
            None => Err(LasError::Key(format!(
                "{} not in {:?}",
                mnemonic,
                self.keys()
            ))),
        }
    }

    /// Delete the item at a position (`del section[i]`); negative indices
    /// count from the end.
    pub fn remove_at(&mut self, index: isize) -> Result<T> {
        let n = self.items.len() as isize;
        let i = if index < 0 { n + index } else { index };
        if i < 0 || i >= n {
            return Err(LasError::Index("list assignment index out of range".into()));
        }
        Ok(self.items.remove(i as usize))
    }

    /// Replace the item whose session mnemonic matches `key`, or append
    /// `newitem` if there is none (`set_item`). Duplicate suffixes are only
    /// recomputed when appending, as in lasio.
    pub fn set_item(&mut self, key: &str, newitem: T) {
        for i in 0..self.items.len() {
            if self.mnemonic_compare(key, self.items[i].mnemonic()) {
                self.items[i] = newitem;
                return;
            }
        }
        self.append(newitem);
    }

    /// Replace the item at a position.
    pub fn replace_at(&mut self, index: usize, newitem: T) -> Result<()> {
        match self.items.get_mut(index) {
            Some(slot) => {
                *slot = newitem;
                Ok(())
            }
            None => Err(LasError::Index("list index out of range".into())),
        }
    }

    /// Append an item and recompute duplicate suffixes for its mnemonic.
    pub fn append(&mut self, newitem: T) {
        let m = newitem.useful_mnemonic().to_string();
        self.items.push(newitem);
        self.assign_duplicate_suffixes(Some(&m));
    }

    /// Insert an item (Python `list.insert` semantics: positions past the
    /// end append) and recompute duplicate suffixes for its mnemonic.
    pub fn insert(&mut self, index: usize, newitem: T) {
        let m = newitem.useful_mnemonic().to_string();
        let i = index.min(self.items.len());
        self.items.insert(i, newitem);
        self.assign_duplicate_suffixes(Some(&m));
    }

    /// Re-assign `:1`, `:2`… suffixes to duplicated mnemonics. With `None`,
    /// every mnemonic is checked.
    pub fn assign_duplicate_suffixes(&mut self, test_mnemonic: Option<&str>) {
        match test_mnemonic {
            None => {
                let mut seen: Vec<String> = Vec::new();
                for item in &self.items {
                    let m = item.useful_mnemonic().to_string();
                    if !seen.contains(&m) {
                        seen.push(m);
                    }
                }
                for m in seen {
                    self.assign_duplicate_suffixes(Some(&m));
                }
            }
            Some(test) => {
                let locations: Vec<usize> = (0..self.items.len())
                    .filter(|&i| self.mnemonic_compare(self.items[i].useful_mnemonic(), test))
                    .collect();
                if locations.len() > 1 {
                    for (n, loc) in locations.into_iter().enumerate() {
                        let item = &mut self.items[loc];
                        let new = format!("{}:{}", item.useful_mnemonic(), n + 1);
                        item.set_session_mnemonic_only(new);
                    }
                }
            }
        }
    }

    /// `(mnemonic, value)` pairs (`dictview()`); duplicate keys keep the
    /// position of the first occurrence and the last value, like a dict.
    pub fn dictview(&self) -> Vec<(String, Value)> {
        let mut out: Vec<(String, Value)> = Vec::new();
        for item in &self.items {
            let k = item.mnemonic().to_string();
            let v = item.value().clone();
            if let Some(e) = out.iter_mut().find(|(key, _)| *key == k) {
                e.1 = v;
            } else {
                out.push((k, v));
            }
        }
        out
    }

    /// JSON representation: a JSON list of each item's JSON *string*
    /// (lasio double-encodes here).
    pub fn json(&self) -> String {
        Json::Array(self.items.iter().map(|i| Json::Str(i.json())).collect()).dumps(false)
    }
}

impl<T: SectionItem> SectionItems<T> {
    /// Set an item's value by mnemonic (`section[mnemonic] = value`).
    pub fn set_item_value(&mut self, key: &str, value: impl Into<Value>) -> Result<()>
    where
        T: HasValueMut,
    {
        let item = self.try_get_mut(key)?;
        *item.value_mut() = value.into();
        Ok(())
    }
}

/// Mutable access to an item's value.
pub trait HasValueMut {
    /// Mutable value.
    fn value_mut(&mut self) -> &mut Value;
}
impl HasValueMut for HeaderItem {
    fn value_mut(&mut self) -> &mut Value {
        &mut self.value
    }
}
impl HasValueMut for CurveItem {
    fn value_mut(&mut self) -> &mut Value {
        &mut self.value
    }
}

impl<T: SectionItem> fmt::Display for SectionItems<T> {
    /// The table printed by `print(section)` in lasio.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut data: Vec<[String; 4]> = vec![
            [
                "Mnemonic".into(),
                "Unit".into(),
                "Value".into(),
                "Description".into(),
            ],
            [
                "--------".into(),
                "----".into(),
                "-----".into(),
                "-----------".into(),
            ],
        ];
        for item in &self.items {
            data.push([
                item.mnemonic().to_string(),
                item.unit().to_string(),
                item.value().to_string(),
                item.descr().to_string(),
            ]);
        }
        let widths: Vec<usize> = (0..4)
            .map(|i| data.iter().map(|r| py_len(&r[i])).max().unwrap_or(0))
            .collect();
        let lines: Vec<String> = data
            .iter()
            .map(|row| {
                row.iter()
                    .enumerate()
                    .map(|(i, s)| ljust(s, widths[i] + 2))
                    .collect::<String>()
            })
            .collect();
        write!(f, "{}", lines.join("\n"))
    }
}

impl<T> Index<usize> for SectionItems<T> {
    type Output = T;
    fn index(&self, index: usize) -> &T {
        &self.items[index]
    }
}

impl<T> IndexMut<usize> for SectionItems<T> {
    fn index_mut(&mut self, index: usize) -> &mut T {
        &mut self.items[index]
    }
}

impl<T: SectionItem> Index<&str> for SectionItems<T> {
    type Output = T;
    /// Panics if the mnemonic is missing (lasio raises `KeyError`); use
    /// [`SectionItems::get`] for a fallible look-up.
    fn index(&self, key: &str) -> &T {
        match self.get(key) {
            Some(i) => i,
            None => panic!("{} not in {:?}", key, self.keys()),
        }
    }
}

impl<T: SectionItem> IndexMut<&str> for SectionItems<T> {
    fn index_mut(&mut self, key: &str) -> &mut T {
        let keys = self.keys();
        match self.get_mut(key) {
            Some(i) => i,
            None => panic!("{key} not in {keys:?}"),
        }
    }
}

impl<'a, T> IntoIterator for &'a SectionItems<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.items.iter()
    }
}

impl<'a, T> IntoIterator for &'a mut SectionItems<T> {
    type Item = &'a mut T;
    type IntoIter = std::slice::IterMut<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.items.iter_mut()
    }
}

impl<T: SectionItem> FromIterator<T> for SectionItems<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        SectionItems::from_items(iter.into_iter().collect())
    }
}
