// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! A digest of a value that a later build computes the same.
//!
//! [`crate::content_fingerprint`] hashes a bundle's RON, which is right for
//! what it serves (one computer asking whether its own last backup still
//! matches) and wrong for a name two computers must agree on: the day a build
//! adds a field to any row, every project hashes differently on it than on the
//! build before, and a field that only ever holds its default has changed
//! nothing a writer wrote.
//!
//! So a value is walked through `serde` and written in an encoding of this
//! module's own, in which **a struct field holding an empty value is not
//! written at all**. Empty is: `None`, `false`, a zero, an empty string, an
//! empty list or map, and a struct every field of which is empty. `Some(x)` is
//! never empty, whatever `x` is, so it never reads as `None`.
//!
//! What follows for whoever adds a field to the bundle:
//!
//! - a field whose default is an empty value changes no digest of a project
//!   that leaves it at its default, on any build;
//! - a field whose default is anything else (`true`, a named variant, a
//!   number) changes every digest. That is a new naming scheme:
//!   [`crate::lineage::NAMING_SCHEME`] goes up with it, and so does
//!   [`crate::manuscript::METHOD`]; the tests that pin the digests of a fixed
//!   project say so before anything ships;
//! - renaming a field renames it here. Renaming a type does not.
//!
//! The encoding is self-delimiting, so that no two values share a digest by
//! running into each other: every string carries its length and every
//! composite its end.

use serde::Serialize;
use serde::ser;

/// The blake3 of `value` in this module's encoding.
pub(crate) fn digest<T: Serialize + ?Sized>(value: &T) -> blake3::Hash {
    let mut out = Vec::new();
    if let Err(e) = value.serialize(Canon { out: &mut out }) {
        // Our own types do not fail to serialise. Were one to, what was written
        // and why it stopped still name the value the same way every time.
        out.extend_from_slice(b"!");
        out.extend_from_slice(e.0.as_bytes());
    }
    blake3::hash(&out)
}

#[derive(Debug)]
pub(crate) struct Error(String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl ser::Error for Error {
    fn custom<T: std::fmt::Display>(msg: T) -> Self {
        Error(msg.to_string())
    }
}

/// Writes one value. Its `Ok` is whether the value was empty.
struct Canon<'a> {
    out: &'a mut Vec<u8>,
}

fn put_str(out: &mut Vec<u8>, tag: u8, s: &[u8]) {
    out.push(tag);
    out.extend_from_slice(&(s.len() as u64).to_le_bytes());
    out.extend_from_slice(s);
}

impl Canon<'_> {
    fn int(self, v: i128) -> Result<bool, Error> {
        self.out.push(b'i');
        self.out.extend_from_slice(&v.to_le_bytes());
        Ok(v == 0)
    }
}

impl<'a> ser::Serializer for Canon<'a> {
    type Ok = bool;
    type Error = Error;
    type SerializeSeq = Items<'a>;
    type SerializeTuple = Items<'a>;
    type SerializeTupleStruct = Items<'a>;
    type SerializeTupleVariant = Items<'a>;
    type SerializeMap = Items<'a>;
    type SerializeStruct = Fields<'a>;
    type SerializeStructVariant = Fields<'a>;

    fn serialize_bool(self, v: bool) -> Result<bool, Error> {
        self.out.extend_from_slice(&[b'b', v as u8]);
        Ok(!v)
    }
    fn serialize_i8(self, v: i8) -> Result<bool, Error> {
        self.int(v.into())
    }
    fn serialize_i16(self, v: i16) -> Result<bool, Error> {
        self.int(v.into())
    }
    fn serialize_i32(self, v: i32) -> Result<bool, Error> {
        self.int(v.into())
    }
    fn serialize_i64(self, v: i64) -> Result<bool, Error> {
        self.int(v.into())
    }
    fn serialize_i128(self, v: i128) -> Result<bool, Error> {
        self.int(v)
    }
    fn serialize_u8(self, v: u8) -> Result<bool, Error> {
        self.int(v.into())
    }
    fn serialize_u16(self, v: u16) -> Result<bool, Error> {
        self.int(v.into())
    }
    fn serialize_u32(self, v: u32) -> Result<bool, Error> {
        self.int(v.into())
    }
    fn serialize_u64(self, v: u64) -> Result<bool, Error> {
        self.int(v.into())
    }
    fn serialize_u128(self, v: u128) -> Result<bool, Error> {
        // Its own tag: a `u128` past `i128::MAX` has no `i128`.
        self.out.push(b'u');
        self.out.extend_from_slice(&v.to_le_bytes());
        Ok(v == 0)
    }
    fn serialize_f32(self, v: f32) -> Result<bool, Error> {
        self.serialize_f64(v.into())
    }
    fn serialize_f64(self, v: f64) -> Result<bool, Error> {
        self.out.push(b'f');
        self.out.extend_from_slice(&v.to_bits().to_le_bytes());
        Ok(v.to_bits() == 0)
    }
    fn serialize_char(self, v: char) -> Result<bool, Error> {
        put_str(self.out, b's', v.encode_utf8(&mut [0; 4]).as_bytes());
        Ok(false)
    }
    fn serialize_str(self, v: &str) -> Result<bool, Error> {
        put_str(self.out, b's', v.as_bytes());
        Ok(v.is_empty())
    }
    fn serialize_bytes(self, v: &[u8]) -> Result<bool, Error> {
        put_str(self.out, b'y', v);
        Ok(v.is_empty())
    }
    fn serialize_none(self) -> Result<bool, Error> {
        self.out.push(b'N');
        Ok(true)
    }
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<bool, Error> {
        self.out.push(b'S');
        value.serialize(Canon { out: self.out })?;
        Ok(false)
    }
    fn serialize_unit(self) -> Result<bool, Error> {
        self.out.push(b'U');
        Ok(true)
    }
    fn serialize_unit_struct(self, _name: &'static str) -> Result<bool, Error> {
        self.serialize_unit()
    }
    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
    ) -> Result<bool, Error> {
        put_str(self.out, b'v', variant.as_bytes());
        Ok(false)
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Result<bool, Error> {
        value.serialize(self)
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<bool, Error> {
        put_str(self.out, b'V', variant.as_bytes());
        value.serialize(Canon { out: self.out })?;
        Ok(false)
    }
    fn serialize_seq(self, _len: Option<usize>) -> Result<Items<'a>, Error> {
        self.out.push(b'[');
        Ok(Items::new(self.out, true))
    }
    fn serialize_tuple(self, _len: usize) -> Result<Items<'a>, Error> {
        self.out.push(b'(');
        Ok(Items::new(self.out, false))
    }
    fn serialize_tuple_struct(self, _name: &'static str, _len: usize) -> Result<Items<'a>, Error> {
        self.out.push(b'(');
        Ok(Items::new(self.out, false))
    }
    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
        _len: usize,
    ) -> Result<Items<'a>, Error> {
        put_str(self.out, b'T', variant.as_bytes());
        Ok(Items::new(self.out, false))
    }
    fn serialize_map(self, _len: Option<usize>) -> Result<Items<'a>, Error> {
        self.out.push(b'{');
        Ok(Items::new(self.out, true))
    }
    fn serialize_struct(self, _name: &'static str, _len: usize) -> Result<Fields<'a>, Error> {
        self.out.push(b'<');
        Ok(Fields {
            out: self.out,
            kept: 0,
            empty_when_bare: true,
        })
    }
    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
        _len: usize,
    ) -> Result<Fields<'a>, Error> {
        put_str(self.out, b'R', variant.as_bytes());
        Ok(Fields {
            out: self.out,
            kept: 0,
            empty_when_bare: false,
        })
    }
    fn collect_str<T: std::fmt::Display + ?Sized>(self, value: &T) -> Result<bool, Error> {
        self.serialize_str(&value.to_string())
    }
    fn is_human_readable(&self) -> bool {
        // A uid is then its text, the form every file of the format holds it in.
        true
    }
}

/// The items of a list, a tuple or a map. None of them is ever left out: an
/// empty value in a list is one of its items.
struct Items<'a> {
    out: &'a mut Vec<u8>,
    count: usize,
    /// A list or a map with nothing in it is empty; a tuple never is.
    empty_when_bare: bool,
}

impl<'a> Items<'a> {
    fn new(out: &'a mut Vec<u8>, empty_when_bare: bool) -> Self {
        Self {
            out,
            count: 0,
            empty_when_bare,
        }
    }
    fn item<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Error> {
        value.serialize(Canon { out: self.out })?;
        self.count += 1;
        Ok(())
    }
    fn close(self) -> Result<bool, Error> {
        self.out.push(b';');
        Ok(self.empty_when_bare && self.count == 0)
    }
}

impl ser::SerializeSeq for Items<'_> {
    type Ok = bool;
    type Error = Error;
    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Error> {
        self.item(value)
    }
    fn end(self) -> Result<bool, Error> {
        self.close()
    }
}

impl ser::SerializeTuple for Items<'_> {
    type Ok = bool;
    type Error = Error;
    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Error> {
        self.item(value)
    }
    fn end(self) -> Result<bool, Error> {
        self.close()
    }
}

impl ser::SerializeTupleStruct for Items<'_> {
    type Ok = bool;
    type Error = Error;
    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Error> {
        self.item(value)
    }
    fn end(self) -> Result<bool, Error> {
        self.close()
    }
}

impl ser::SerializeTupleVariant for Items<'_> {
    type Ok = bool;
    type Error = Error;
    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Error> {
        self.item(value)
    }
    fn end(self) -> Result<bool, Error> {
        self.close()
    }
}

impl ser::SerializeMap for Items<'_> {
    type Ok = bool;
    type Error = Error;
    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), Error> {
        self.item(key)
    }
    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Error> {
        value.serialize(Canon { out: self.out })?;
        Ok(())
    }
    fn end(self) -> Result<bool, Error> {
        self.close()
    }
}

/// The fields of a struct: each written under its name, unless it is empty.
struct Fields<'a> {
    out: &'a mut Vec<u8>,
    kept: usize,
    /// A struct with no field left is empty; a variant never is, since which
    /// variant it is says something.
    empty_when_bare: bool,
}

impl Fields<'_> {
    fn field<T: Serialize + ?Sized>(&mut self, key: &'static str, value: &T) -> Result<(), Error> {
        let before = self.out.len();
        put_str(self.out, b'k', key.as_bytes());
        if value.serialize(Canon { out: self.out })? {
            self.out.truncate(before);
        } else {
            self.kept += 1;
        }
        Ok(())
    }
    fn close(self) -> Result<bool, Error> {
        self.out.push(b'>');
        Ok(self.empty_when_bare && self.kept == 0)
    }
}

impl ser::SerializeStruct for Fields<'_> {
    type Ok = bool;
    type Error = Error;
    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), Error> {
        self.field(key, value)
    }
    fn end(self) -> Result<bool, Error> {
        self.close()
    }
}

impl ser::SerializeStructVariant for Fields<'_> {
    type Ok = bool;
    type Error = Error;
    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), Error> {
        self.field(key, value)
    }
    fn end(self) -> Result<bool, Error> {
        self.close()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[derive(Serialize)]
    struct Before {
        title: String,
        words: u64,
        tags: Vec<String>,
    }

    /// `Before`, as a later build defines it: four more fields.
    #[derive(Serialize, Default)]
    struct After {
        title: String,
        words: u64,
        tags: Vec<String>,
        pinned: bool,
        note: Option<String>,
        marks: BTreeMap<u64, String>,
        colour: Colour,
    }

    #[derive(Serialize, Default)]
    struct Colour {
        name: String,
        alpha: u8,
    }

    fn after() -> After {
        After {
            title: "Tidewrack".into(),
            words: 7,
            tags: vec!["sea".into()],
            ..Default::default()
        }
    }

    #[test]
    fn a_field_added_later_and_left_empty_changes_no_digest() {
        let before = Before {
            title: "Tidewrack".into(),
            words: 7,
            tags: vec!["sea".into()],
        };
        assert_eq!(digest(&before), digest(&after()));
    }

    #[test]
    fn a_field_added_later_and_filled_in_changes_the_digest() {
        let filled = [
            After {
                pinned: true,
                ..after()
            },
            After {
                note: Some(String::new()),
                ..after()
            },
            After {
                marks: [(0, String::new())].into(),
                ..after()
            },
            After {
                colour: Colour {
                    name: String::new(),
                    alpha: 1,
                },
                ..after()
            },
        ];
        let plain = digest(&after());
        let mut seen = vec![plain];
        for value in &filled {
            let d = digest(value);
            assert!(!seen.contains(&d), "each is another value");
            seen.push(d);
        }
    }

    #[test]
    fn an_empty_item_of_a_list_is_still_an_item() {
        assert_ne!(digest(&vec![0u8]), digest(&Vec::<u8>::new()));
        assert_ne!(digest(&vec![0u8, 0]), digest(&vec![0u8]));
        assert_ne!(digest(&vec![""]), digest(&Vec::<&str>::new()));
        assert_ne!(digest(&(0u8, 0u8)), digest(&(0u8,)));
    }

    #[test]
    fn no_two_values_run_into_each_other() {
        assert_ne!(digest(&("ab", "c")), digest(&("a", "bc")));
        assert_ne!(
            digest(&vec![vec![1u8], vec![]]),
            digest(&vec![vec![], vec![1u8]])
        );
        assert_ne!(digest(&Some(0u8)), digest(&None::<u8>));
        assert_ne!(digest(&0u8), digest(&false));
    }

    #[test]
    fn a_uid_is_named_by_its_text() {
        let uid = uuid::Uuid::from_u128(7);
        assert_eq!(digest(&uid), digest(&uid.to_string()));
    }
}
