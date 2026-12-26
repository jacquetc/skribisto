// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Three-way merge of a row's fields, and of a list of rows.
//!
//! A row is read as the map of fields its file holds, so a field a later
//! version of the format adds is merged like the others and never left to
//! one side without a word. What a field is (a moment nobody wrote, a set, a
//! value) is said by the caller, by the field's name.

use crate::Side;
use crate::plan::{At, Choice, Conflict, ConflictKind, Cx, RowKind};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// How one field is merged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rule {
    /// Not merged here: the project's value stands, and the caller sets it.
    Skip,
    /// A moment the application stamps: the later one, and never a change.
    Volatile,
    /// A list read as a set: what either added, less what either removed.
    Set,
    /// One value: a change by one side is followed, two different changes are
    /// a conflict.
    Scalar,
}

/// What a caller says about a kind of row.
pub(crate) struct Spec<'s> {
    /// The rule of the field at this dotted path.
    pub(crate) rule: &'s dyn Fn(&str) -> Rule,
    /// A value of the field at this path, as the writer reads it.
    pub(crate) show: &'s dyn Fn(&str, &Value) -> String,
}

/// The usual rule of a field, by its name: the moments are volatile, the
/// row's own number and uid are the caller's.
pub(crate) fn usual(field: &str) -> Rule {
    let name = field.rsplit('.').next().unwrap_or(field);
    match name {
        "created_at" | "updated_at" => Rule::Volatile,
        "file_id" | "uid" => Rule::Skip,
        _ => Rule::Scalar,
    }
}

/// A value as the writer reads it, when nothing better is known.
pub(crate) fn plain(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Bool(true) => "yes".into(),
        Value::Bool(false) => "no".into(),
        other => other.to_string(),
    }
}

fn fields<T: Serialize>(row: &T) -> Map<String, Value> {
    match serde_json::to_value(row) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

/// Whether two rows differ in anything a merge looks at.
pub(crate) fn differs<T: Serialize>(spec: &Spec<'_>, a: &T, b: &T) -> bool {
    fn strip(spec: &Spec<'_>, path: &str, map: &mut Map<String, Value>) {
        let keys: Vec<String> = map.keys().cloned().collect();
        for key in keys {
            let at = if path.is_empty() {
                key.clone()
            } else {
                format!("{path}.{key}")
            };
            match (spec.rule)(&at) {
                Rule::Skip | Rule::Volatile => {
                    map.remove(&key);
                }
                Rule::Set => {
                    if let Some(Value::Array(list)) = map.get_mut(&key) {
                        list.sort_by_key(|v| v.to_string());
                        list.dedup();
                    }
                }
                Rule::Scalar => {
                    if let Some(Value::Object(inner)) = map.get_mut(&key) {
                        strip(spec, &at, inner);
                    }
                }
            }
        }
    }
    let (mut a, mut b) = (fields(a), fields(b));
    strip(spec, "", &mut a);
    strip(spec, "", &mut b);
    a != b
}

/// One value given three ways. A change by one side is followed; two
/// different changes are a conflict on the row `at`, named `key`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn scalar<V: Clone + PartialEq>(
    cx: &mut Cx<'_>,
    at: &At<'_>,
    key: &str,
    what: &str,
    kind: ConflictKind,
    base: Option<&V>,
    mine: &V,
    other: &V,
    show: &dyn Fn(&V) -> String,
) -> V {
    scalar_preferring(
        cx,
        at,
        key,
        what,
        kind,
        base,
        mine,
        other,
        show,
        Choice::Mine,
    )
}

/// [`scalar`], with the answer a conflict has until the writer gives one.
#[allow(clippy::too_many_arguments)]
pub(crate) fn scalar_preferring<V: Clone + PartialEq>(
    cx: &mut Cx<'_>,
    at: &At<'_>,
    key: &str,
    what: &str,
    kind: ConflictKind,
    base: Option<&V>,
    mine: &V,
    other: &V,
    show: &dyn Fn(&V) -> String,
    default: Choice,
) -> V {
    if mine == other {
        return mine.clone();
    }
    if base == Some(mine) {
        cx.changed(at, Side::Other);
        return other.clone();
    }
    if base == Some(other) {
        cx.changed(at, Side::Mine);
        return mine.clone();
    }
    let chosen = cx.conflict(
        at,
        Conflict {
            key: key.to_string(),
            kind,
            what: what.to_string(),
            mine: show(mine),
            other: show(other),
            base: base.map(show).unwrap_or_default(),
            default: Some(default),
            allowed: vec![Choice::Mine, Choice::Other],
            chosen: None,
        },
    );
    match chosen {
        Some(Choice::Other) => other.clone(),
        _ => mine.clone(),
    }
}

/// Whether a field holds nothing.
fn empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(s) => s.is_empty(),
        Value::Array(list) => list.is_empty(),
        _ => false,
    }
}

/// What every one of `values` says, when there is one and they all say the
/// same: the common version of something, as far as it is known. Two common
/// states that disagree leave it unknown.
pub(crate) fn agreed<V: PartialEq>(values: impl IntoIterator<Item = V>) -> Option<V> {
    let mut values = values.into_iter();
    let first = values.next()?;
    values.all(|v| v == first).then_some(first)
}

/// A list read as a set, three ways: the project's order, then what the copy
/// added, less what either removed. Something is removed when every common
/// state had it; with no common state nothing is taken for removed.
fn set(
    cx: &mut Cx<'_>,
    at: &At<'_>,
    bases: &[&Vec<Value>],
    mine: &[Value],
    other: &[Value],
) -> Vec<Value> {
    let in_base = |v: &Value| !bases.is_empty() && bases.iter().all(|b| b.contains(v));
    let mut out: Vec<Value> = Vec::new();
    for v in mine {
        if in_base(v) && !other.contains(v) {
            cx.changed(at, Side::Other);
        } else if !out.contains(v) {
            out.push(v.clone());
        }
        if !in_base(v) && !other.contains(v) {
            cx.changed(at, Side::Mine);
        }
    }
    for v in other {
        if mine.contains(v) {
            continue;
        }
        if in_base(v) {
            cx.changed(at, Side::Mine);
        } else {
            cx.changed(at, Side::Other);
            if !out.contains(v) {
                out.push(v.clone());
            }
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn merge_map(
    cx: &mut Cx<'_>,
    at: &At<'_>,
    prefix: &str,
    path: &str,
    spec: &Spec<'_>,
    bases: &[&Map<String, Value>],
    mine: &Map<String, Value>,
    other: &Map<String, Value>,
) -> Map<String, Value> {
    let mut out = Map::new();
    // A field one file leaves out reads as nothing there.
    let mut keys: Vec<&String> = mine.keys().collect();
    keys.extend(other.keys().filter(|k| !mine.contains_key(*k)));
    for key in keys {
        let field = if path.is_empty() {
            key.clone()
        } else {
            format!("{path}.{key}")
        };
        let null = Value::Null;
        let m = mine.get(key).unwrap_or(&null);
        let o = other.get(key).unwrap_or(&null);
        let b = agreed(bases.iter().map(|b| b.get(key).unwrap_or(&null)));
        // With nothing known of what the two had in common, a value only
        // the copy has is not taken for removed by the project.
        let prefer = if bases.is_empty() && empty(m) && !empty(o) {
            Choice::Other
        } else {
            Choice::Mine
        };
        let merged = match (spec.rule)(&field) {
            Rule::Skip => {
                if mine.contains_key(key) {
                    m.clone()
                } else {
                    continue;
                }
            }
            Rule::Volatile => match (m, o) {
                (Value::String(a), Value::String(b)) if b > a => o.clone(),
                (Value::Null, _) => o.clone(),
                _ => m.clone(),
            },
            Rule::Set => match (m, o) {
                (Value::Array(ml), Value::Array(ol)) => Value::Array(set(
                    cx,
                    at,
                    &bases
                        .iter()
                        .filter_map(|b| b.get(key).and_then(Value::as_array))
                        .collect::<Vec<_>>(),
                    ml,
                    ol,
                )),
                _ => scalar_preferring(
                    cx,
                    at,
                    &format!("{prefix}/{field}"),
                    &field,
                    ConflictKind::Scalar,
                    b,
                    m,
                    o,
                    &|v| (spec.show)(&field, v),
                    prefer,
                ),
            },
            Rule::Scalar => match (m, o) {
                (Value::Object(mm), Value::Object(om)) => Value::Object(merge_map(
                    cx,
                    at,
                    prefix,
                    &field,
                    spec,
                    &bases
                        .iter()
                        .filter_map(|b| b.get(key).and_then(Value::as_object))
                        .collect::<Vec<_>>(),
                    mm,
                    om,
                )),
                _ => scalar_preferring(
                    cx,
                    at,
                    &format!("{prefix}/{field}"),
                    &field,
                    ConflictKind::Scalar,
                    b,
                    m,
                    o,
                    &|v| (spec.show)(&field, v),
                    prefer,
                ),
            },
        };
        if merged.is_null() && !(mine.contains_key(key) && other.contains_key(key)) {
            // Nothing there, and a file that leaves the field out: left out.
            continue;
        }
        out.insert(key.clone(), merged);
    }
    out
}

/// A row both files have, merged field by field. Conflicts go on the row
/// `at`, each named `prefix` and the field's path.
pub(crate) fn merge_struct<T: Serialize + DeserializeOwned + Clone>(
    cx: &mut Cx<'_>,
    at: &At<'_>,
    prefix: &str,
    spec: &Spec<'_>,
    bases: &[&T],
    mine: &T,
    other: &T,
) -> T {
    let b: Vec<Map<String, Value>> = bases.iter().map(|b| fields(*b)).collect();
    let merged = merge_map(
        cx,
        at,
        prefix,
        "",
        spec,
        &b.iter().collect::<Vec<_>>(),
        &fields(mine),
        &fields(other),
    );
    // A map of a row's own fields reads back as the row. Should it not (a
    // value no field takes), the project's row stands.
    serde_json::from_value(Value::Object(merged)).unwrap_or_else(|_| mine.clone())
}

/// What a caller says about a list of rows.
pub(crate) struct Rows<'s, T> {
    pub(crate) kind: RowKind,
    /// What a row's key starts with.
    pub(crate) prefix: &'s str,
    /// A row's lasting identity among the rows of its list.
    pub(crate) id: &'s dyn Fn(&T) -> String,
    pub(crate) title: &'s dyn Fn(&T) -> String,
    pub(crate) spec: Spec<'s>,
    /// The one row every difference is noted on, when the rows of the list
    /// are not rows of the plan themselves (the comments of a text).
    pub(crate) on: Option<At<'s>>,
    /// Whether a side changed this row, beyond its own fields (an item's
    /// texts, what was put under it).
    pub(crate) also_changed: &'s dyn Fn(&str, Side) -> bool,
    /// Whether the order of the rows is something the writer set (a ladder
    /// of statuses, the binders) and not only the order they were made in.
    pub(crate) ordered: bool,
}

/// No change beyond a row's own fields.
pub(crate) fn nothing_else(_: &str, _: Side) -> bool {
    false
}

/// A list of rows, three ways. Returns the merged rows in the project's
/// order, each row the copy added after the row it follows there. For a list
/// whose order the writer sets ([`Rows::ordered`]), an order only the copy
/// changed is the copy's, and two different orders are a conflict named
/// `<prefix>/order`.
///
/// A row both have is merged field by field. A row one side added is kept. A
/// row one side removed goes, unless the other changed it: then the writer
/// is asked, and it stays until they say otherwise. With no common state
/// nothing is taken for removed. With several (`bases`: two files that each
/// merged the same two), a row is taken for removed only when every one of
/// them had it, and one that only some had is asked about like a changed
/// one. So is one only known from before the state the two last had in common
/// ([`Cx::known_before`]), unless it is in the trash.
pub(crate) fn merge_rows<T: Serialize + DeserializeOwned + Clone>(
    cx: &mut Cx<'_>,
    rows: &Rows<'_, T>,
    bases: &[&[T]],
    mine: &[T],
    other: &[T],
) -> Vec<T> {
    // Each row's identity in its list. Two rows of one list that nothing
    // tells apart (two comments without a uid made at one moment with the
    // same words) are each a row of their own: the second is the second of
    // that identity, paired with the second of it on the other side, and
    // never dropped as the same row again.
    let ids_of = |list: &[T]| -> Vec<String> {
        let mut taken: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        let mut seen: BTreeMap<String, usize> = BTreeMap::new();
        list.iter()
            .map(|row| {
                let id = (rows.id)(row);
                let n = seen.entry(id.clone()).or_insert(0);
                *n += 1;
                let mut name = if *n == 1 {
                    id.clone()
                } else {
                    format!("{id}#{n}")
                };
                let mut more = *n;
                while taken.contains(&name) {
                    more += 1;
                    name = format!("{id}#{more}");
                }
                taken.insert(name.clone());
                name
            })
            .collect()
    };
    let (mine_ids, other_ids) = (ids_of(mine), ids_of(other));
    let base_ids: Vec<Vec<String>> = bases.iter().map(|b| ids_of(b)).collect();
    let index = |ids: &[String]| -> BTreeMap<String, usize> {
        ids.iter()
            .enumerate()
            .map(|(i, id)| (id.clone(), i))
            .collect()
    };
    let (mi, oi) = (index(&mine_ids), index(&other_ids));
    let bi: Vec<BTreeMap<String, usize>> = base_ids.iter().map(|b| index(b)).collect();
    // The row in each common state that has it.
    let in_bases = |id: &str| -> Vec<&T> {
        bases
            .iter()
            .zip(&bi)
            .filter_map(|(list, index)| index.get(id).map(|i| &list[*i]))
            .collect()
    };
    // Whether the row `id`, which only `side` still has, stays.
    let survives = |cx: &mut Cx<'_>, id: &str, row: &T, side: Side| -> bool {
        let title = (rows.title)(row);
        let key = format!("{}/{id}", rows.prefix);
        let own = At {
            key: &key,
            kind: rows.kind,
            title: &title,
        };
        let at = rows.on.unwrap_or(own);
        let was = in_bases(id);
        let known_before = cx.known_before.contains(&key);
        if was.is_empty() && !known_before {
            cx.changed(&at, side);
            return true;
        }
        // Known to both once, and nothing says what either did to it since: only what
        // is in the trash goes by itself.
        let in_trash = fields(row).get("activated") == Some(&Value::Bool(false));
        let everywhere = !was.is_empty() && was.len() == bases.len() || known_before && in_trash;
        let changed =
            was.iter().any(|was| differs(&rows.spec, *was, row)) || (rows.also_changed)(id, side);
        if everywhere && !changed {
            cx.changed(&at, side.opposite());
            return false;
        }
        let keep = match side {
            Side::Mine => Choice::Mine,
            Side::Other => Choice::Other,
        };
        let (mine, other) = match side {
            Side::Mine => (title.clone(), String::new()),
            Side::Other => (String::new(), title.clone()),
        };
        let chosen = cx.conflict(
            &at,
            Conflict {
                key: format!("{key}/removed"),
                kind: ConflictKind::RemovedVsChanged,
                what: title.clone(),
                mine,
                other,
                base: was
                    .first()
                    .map_or_else(|| title.clone(), |was| (rows.title)(was)),
                default: Some(keep),
                allowed: vec![Choice::Mine, Choice::Other],
                chosen: None,
            },
        );
        chosen == Some(keep)
    };
    let mut out: Vec<(String, T)> = Vec::new();
    for (row, id) in mine.iter().zip(&mine_ids) {
        let id = id.clone();
        match oi.get(&id) {
            Some(j) => {
                let title = (rows.title)(row);
                let key = format!("{}/{id}", rows.prefix);
                let own = At {
                    key: &key,
                    kind: rows.kind,
                    title: &title,
                };
                let at = rows.on.unwrap_or(own);
                let merged =
                    merge_struct(cx, &at, &key, &rows.spec, &in_bases(&id), row, &other[*j]);
                out.push((id, merged));
            }
            None => {
                if survives(cx, &id, row, Side::Mine) {
                    out.push((id, row.clone()));
                }
            }
        }
    }
    let mut last: Option<String> = None;
    for (row, id) in other.iter().zip(&other_ids) {
        let id = id.clone();
        if mi.contains_key(&id) {
            last = Some(id);
            continue;
        }
        if !survives(cx, &id, row, Side::Other) {
            continue;
        }
        let after = last
            .as_ref()
            .and_then(|l| out.iter().position(|(id, _)| id == l));
        match after {
            Some(p) => out.insert(p + 1, (id.clone(), row.clone())),
            None if last.is_none() => out.insert(0, (id.clone(), row.clone())),
            None => out.push((id.clone(), row.clone())),
        }
        last = Some(id);
    }
    if rows.ordered {
        // The order of the rows every state has: all that can be compared.
        let everywhere = |id: &String| {
            mi.contains_key(id) && oi.contains_key(id) && bi.iter().all(|b| b.contains_key(id))
        };
        let order = |ids: &[String]| -> Vec<String> {
            ids.iter().filter(|id| everywhere(id)).cloned().collect()
        };
        let (mo, oo) = (order(&mine_ids), order(&other_ids));
        if mo != oo {
            let was = agreed(base_ids.iter().map(|b| order(b)));
            let key = format!("{}/order", rows.prefix);
            let own = At {
                key: &key,
                kind: rows.kind,
                title: "",
            };
            let at = rows.on.unwrap_or(own);
            let take_other = if was.as_ref() == Some(&mo) {
                cx.changed(&at, Side::Other);
                true
            } else if was.as_ref() == Some(&oo) {
                cx.changed(&at, Side::Mine);
                false
            } else {
                let titles = |list: &[T]| {
                    list.iter()
                        .map(|row| (rows.title)(row))
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                let chosen = cx.conflict(
                    &at,
                    Conflict {
                        key: key.clone(),
                        kind: ConflictKind::Scalar,
                        what: "order".to_string(),
                        mine: titles(mine),
                        other: titles(other),
                        base: String::new(),
                        default: Some(Choice::Mine),
                        allowed: vec![Choice::Mine, Choice::Other],
                        chosen: None,
                    },
                );
                chosen == Some(Choice::Other)
            };
            if take_other {
                // The copy's order, each row only the project has after the
                // row it follows in the project.
                let mut rest: BTreeMap<String, T> = out.into_iter().collect();
                let mut placed: Vec<(String, T)> = Vec::new();
                for id in &other_ids {
                    let id = id.clone();
                    if let Some(row) = rest.remove(&id) {
                        placed.push((id, row));
                    }
                }
                let mut last: Option<String> = None;
                for id in &mine_ids {
                    let id = id.clone();
                    let Some(row) = rest.remove(&id) else {
                        if placed.iter().any(|(p, _)| *p == id) {
                            last = Some(id);
                        }
                        continue;
                    };
                    let after = last
                        .as_ref()
                        .and_then(|l| placed.iter().position(|(id, _)| id == l));
                    match after {
                        Some(p) => placed.insert(p + 1, (id.clone(), row)),
                        None => placed.insert(0, (id.clone(), row)),
                    }
                    last = Some(id);
                }
                out = placed;
            }
        }
    }
    out.into_iter().map(|(_, row)| row).collect()
}
