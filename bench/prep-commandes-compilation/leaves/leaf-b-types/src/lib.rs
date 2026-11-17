//! A leaf of `prep-commandes-compilation`: fifty structures that derive `Serialize` and
//! `Deserialize` and `JsonSchema`; the crate an incremental build edits by one line.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

// The leaf compiles serde_json without using it: it names it, so that Cargo sees every
// declared dependency used (lint `unused_dependencies`).
// The compiler now reads these dependencies at each build of the leaf, as for a crate that
// uses them; no package and no code are added.
use serde_json as _;

/// The line the bench edits for an incremental build.
pub const REVISION: u32 = 0;

/// Record 0 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record00 {
    /// Field 0 of record 0.
    pub id_0: u32,
    /// Field 1 of record 0.
    pub name_1: f64,
    /// Field 2 of record 0.
    pub weight_2: String,
    /// Field 3 of record 0.
    pub enabled_3: bool,
    /// Field 4 of record 0.
    pub items_4: Vec<u32>,
}

/// Record 1 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record01 {
    /// Field 0 of record 1.
    pub name_0: bool,
    /// Field 1 of record 1.
    pub weight_1: Vec<u32>,
    /// Field 2 of record 1.
    pub enabled_2: Option<String>,
    /// Field 3 of record 1.
    pub items_3: u64,
    /// Field 4 of record 1.
    pub label_4: Vec<String>,
    /// Field 5 of record 1.
    pub stamp_5: i64,
}

/// Record 2 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record02 {
    /// Field 0 of record 2.
    pub weight_0: u64,
    /// Field 1 of record 2.
    pub enabled_1: Vec<String>,
    /// Field 2 of record 2.
    pub items_2: i64,
    /// Field 3 of record 2.
    pub label_3: Option<f64>,
    /// Field 4 of record 2.
    pub stamp_4: u32,
    /// Field 5 of record 2.
    pub tags_5: f64,
    /// Field 6 of record 2.
    pub offset_6: String,
    /// A record nested in this one.
    pub nested: Record00,
}

/// Record 3 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record03 {
    /// Field 0 of record 3.
    pub enabled_0: Option<f64>,
    /// Field 1 of record 3.
    pub items_1: u32,
    /// Field 2 of record 3.
    pub label_2: f64,
    /// Field 3 of record 3.
    pub stamp_3: String,
    /// Field 4 of record 3.
    pub tags_4: bool,
    /// Field 5 of record 3.
    pub offset_5: Vec<u32>,
    /// Field 6 of record 3.
    pub ratio_6: Option<String>,
    /// Field 7 of record 3.
    pub parent_7: u64,
    /// A record nested in this one.
    pub nested: Record01,
}

/// Record 4 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record04 {
    /// Field 0 of record 4.
    pub items_0: String,
    /// Field 1 of record 4.
    pub label_1: bool,
    /// Field 2 of record 4.
    pub stamp_2: Vec<u32>,
    /// Field 3 of record 4.
    pub tags_3: Option<String>,
    /// Field 4 of record 4.
    pub offset_4: u64,
    /// A record nested in this one.
    pub nested: Record02,
}

/// Record 5 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record05 {
    /// Field 0 of record 5.
    pub label_0: Option<String>,
    /// Field 1 of record 5.
    pub stamp_1: u64,
    /// Field 2 of record 5.
    pub tags_2: Vec<String>,
    /// Field 3 of record 5.
    pub offset_3: i64,
    /// Field 4 of record 5.
    pub ratio_4: Option<f64>,
    /// Field 5 of record 5.
    pub parent_5: u32,
    /// A record nested in this one.
    pub nested: Record03,
    /// Records listed in this one.
    pub listed: Vec<Record00>,
}

/// Record 6 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record06 {
    /// Field 0 of record 6.
    pub stamp_0: i64,
    /// Field 1 of record 6.
    pub tags_1: Option<f64>,
    /// Field 2 of record 6.
    pub offset_2: u32,
    /// Field 3 of record 6.
    pub ratio_3: f64,
    /// Field 4 of record 6.
    pub parent_4: String,
    /// Field 5 of record 6.
    pub children_5: bool,
    /// Field 6 of record 6.
    pub id_6: Vec<u32>,
    /// A record nested in this one.
    pub nested: Record04,
}

/// Record 7 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record07 {
    /// Field 0 of record 7.
    pub tags_0: f64,
    /// Field 1 of record 7.
    pub offset_1: String,
    /// Field 2 of record 7.
    pub ratio_2: bool,
    /// Field 3 of record 7.
    pub parent_3: Vec<u32>,
    /// Field 4 of record 7.
    pub children_4: Option<String>,
    /// Field 5 of record 7.
    pub id_5: u64,
    /// Field 6 of record 7.
    pub name_6: Vec<String>,
    /// Field 7 of record 7.
    pub weight_7: i64,
    /// A record nested in this one.
    pub nested: Record05,
}

/// Record 8 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record08 {
    /// Field 0 of record 8.
    pub offset_0: Vec<u32>,
    /// Field 1 of record 8.
    pub ratio_1: Option<String>,
    /// Field 2 of record 8.
    pub parent_2: u64,
    /// Field 3 of record 8.
    pub children_3: Vec<String>,
    /// Field 4 of record 8.
    pub id_4: i64,
    /// A record nested in this one.
    pub nested: Record06,
}

/// Record 9 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record09 {
    /// Field 0 of record 9.
    pub ratio_0: Vec<String>,
    /// Field 1 of record 9.
    pub parent_1: i64,
    /// Field 2 of record 9.
    pub children_2: Option<f64>,
    /// Field 3 of record 9.
    pub id_3: u32,
    /// Field 4 of record 9.
    pub name_4: f64,
    /// Field 5 of record 9.
    pub weight_5: String,
    /// A record nested in this one.
    pub nested: Record07,
}

/// Record 10 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record10 {
    /// Field 0 of record 10.
    pub parent_0: u32,
    /// Field 1 of record 10.
    pub children_1: f64,
    /// Field 2 of record 10.
    pub id_2: String,
    /// Field 3 of record 10.
    pub name_3: bool,
    /// Field 4 of record 10.
    pub weight_4: Vec<u32>,
    /// Field 5 of record 10.
    pub enabled_5: Option<String>,
    /// Field 6 of record 10.
    pub items_6: u64,
    /// A record nested in this one.
    pub nested: Record08,
    /// Records listed in this one.
    pub listed: Vec<Record05>,
}

/// Record 11 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record11 {
    /// Field 0 of record 11.
    pub children_0: bool,
    /// Field 1 of record 11.
    pub id_1: Vec<u32>,
    /// Field 2 of record 11.
    pub name_2: Option<String>,
    /// Field 3 of record 11.
    pub weight_3: u64,
    /// Field 4 of record 11.
    pub enabled_4: Vec<String>,
    /// Field 5 of record 11.
    pub items_5: i64,
    /// Field 6 of record 11.
    pub label_6: Option<f64>,
    /// Field 7 of record 11.
    pub stamp_7: u32,
    /// A record nested in this one.
    pub nested: Record09,
}

/// Record 12 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record12 {
    /// Field 0 of record 12.
    pub id_0: u64,
    /// Field 1 of record 12.
    pub name_1: Vec<String>,
    /// Field 2 of record 12.
    pub weight_2: i64,
    /// Field 3 of record 12.
    pub enabled_3: Option<f64>,
    /// Field 4 of record 12.
    pub items_4: u32,
    /// A record nested in this one.
    pub nested: Record10,
}

/// Record 13 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record13 {
    /// Field 0 of record 13.
    pub name_0: Option<f64>,
    /// Field 1 of record 13.
    pub weight_1: u32,
    /// Field 2 of record 13.
    pub enabled_2: f64,
    /// Field 3 of record 13.
    pub items_3: String,
    /// Field 4 of record 13.
    pub label_4: bool,
    /// Field 5 of record 13.
    pub stamp_5: Vec<u32>,
    /// A record nested in this one.
    pub nested: Record11,
}

/// Record 14 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record14 {
    /// Field 0 of record 14.
    pub weight_0: String,
    /// Field 1 of record 14.
    pub enabled_1: bool,
    /// Field 2 of record 14.
    pub items_2: Vec<u32>,
    /// Field 3 of record 14.
    pub label_3: Option<String>,
    /// Field 4 of record 14.
    pub stamp_4: u64,
    /// Field 5 of record 14.
    pub tags_5: Vec<String>,
    /// Field 6 of record 14.
    pub offset_6: i64,
    /// A record nested in this one.
    pub nested: Record12,
}

/// Record 15 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record15 {
    /// Field 0 of record 15.
    pub enabled_0: Option<String>,
    /// Field 1 of record 15.
    pub items_1: u64,
    /// Field 2 of record 15.
    pub label_2: Vec<String>,
    /// Field 3 of record 15.
    pub stamp_3: i64,
    /// Field 4 of record 15.
    pub tags_4: Option<f64>,
    /// Field 5 of record 15.
    pub offset_5: u32,
    /// Field 6 of record 15.
    pub ratio_6: f64,
    /// Field 7 of record 15.
    pub parent_7: String,
    /// A record nested in this one.
    pub nested: Record13,
    /// Records listed in this one.
    pub listed: Vec<Record10>,
}

/// Record 16 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record16 {
    /// Field 0 of record 16.
    pub items_0: i64,
    /// Field 1 of record 16.
    pub label_1: Option<f64>,
    /// Field 2 of record 16.
    pub stamp_2: u32,
    /// Field 3 of record 16.
    pub tags_3: f64,
    /// Field 4 of record 16.
    pub offset_4: String,
    /// A record nested in this one.
    pub nested: Record14,
}

/// Record 17 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record17 {
    /// Field 0 of record 17.
    pub label_0: f64,
    /// Field 1 of record 17.
    pub stamp_1: String,
    /// Field 2 of record 17.
    pub tags_2: bool,
    /// Field 3 of record 17.
    pub offset_3: Vec<u32>,
    /// Field 4 of record 17.
    pub ratio_4: Option<String>,
    /// Field 5 of record 17.
    pub parent_5: u64,
    /// A record nested in this one.
    pub nested: Record15,
}

/// Record 18 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record18 {
    /// Field 0 of record 18.
    pub stamp_0: Vec<u32>,
    /// Field 1 of record 18.
    pub tags_1: Option<String>,
    /// Field 2 of record 18.
    pub offset_2: u64,
    /// Field 3 of record 18.
    pub ratio_3: Vec<String>,
    /// Field 4 of record 18.
    pub parent_4: i64,
    /// Field 5 of record 18.
    pub children_5: Option<f64>,
    /// Field 6 of record 18.
    pub id_6: u32,
    /// A record nested in this one.
    pub nested: Record16,
}

/// Record 19 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record19 {
    /// Field 0 of record 19.
    pub tags_0: Vec<String>,
    /// Field 1 of record 19.
    pub offset_1: i64,
    /// Field 2 of record 19.
    pub ratio_2: Option<f64>,
    /// Field 3 of record 19.
    pub parent_3: u32,
    /// Field 4 of record 19.
    pub children_4: f64,
    /// Field 5 of record 19.
    pub id_5: String,
    /// Field 6 of record 19.
    pub name_6: bool,
    /// Field 7 of record 19.
    pub weight_7: Vec<u32>,
    /// A record nested in this one.
    pub nested: Record17,
}

/// Record 20 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record20 {
    /// Field 0 of record 20.
    pub offset_0: u32,
    /// Field 1 of record 20.
    pub ratio_1: f64,
    /// Field 2 of record 20.
    pub parent_2: String,
    /// Field 3 of record 20.
    pub children_3: bool,
    /// Field 4 of record 20.
    pub id_4: Vec<u32>,
    /// A record nested in this one.
    pub nested: Record18,
    /// Records listed in this one.
    pub listed: Vec<Record15>,
}

/// Record 21 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record21 {
    /// Field 0 of record 21.
    pub ratio_0: bool,
    /// Field 1 of record 21.
    pub parent_1: Vec<u32>,
    /// Field 2 of record 21.
    pub children_2: Option<String>,
    /// Field 3 of record 21.
    pub id_3: u64,
    /// Field 4 of record 21.
    pub name_4: Vec<String>,
    /// Field 5 of record 21.
    pub weight_5: i64,
    /// A record nested in this one.
    pub nested: Record19,
}

/// Record 22 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record22 {
    /// Field 0 of record 22.
    pub parent_0: u64,
    /// Field 1 of record 22.
    pub children_1: Vec<String>,
    /// Field 2 of record 22.
    pub id_2: i64,
    /// Field 3 of record 22.
    pub name_3: Option<f64>,
    /// Field 4 of record 22.
    pub weight_4: u32,
    /// Field 5 of record 22.
    pub enabled_5: f64,
    /// Field 6 of record 22.
    pub items_6: String,
    /// A record nested in this one.
    pub nested: Record20,
}

/// Record 23 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record23 {
    /// Field 0 of record 23.
    pub children_0: Option<f64>,
    /// Field 1 of record 23.
    pub id_1: u32,
    /// Field 2 of record 23.
    pub name_2: f64,
    /// Field 3 of record 23.
    pub weight_3: String,
    /// Field 4 of record 23.
    pub enabled_4: bool,
    /// Field 5 of record 23.
    pub items_5: Vec<u32>,
    /// Field 6 of record 23.
    pub label_6: Option<String>,
    /// Field 7 of record 23.
    pub stamp_7: u64,
    /// A record nested in this one.
    pub nested: Record21,
}

/// Record 24 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record24 {
    /// Field 0 of record 24.
    pub id_0: String,
    /// Field 1 of record 24.
    pub name_1: bool,
    /// Field 2 of record 24.
    pub weight_2: Vec<u32>,
    /// Field 3 of record 24.
    pub enabled_3: Option<String>,
    /// Field 4 of record 24.
    pub items_4: u64,
    /// A record nested in this one.
    pub nested: Record22,
}

/// Record 25 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record25 {
    /// Field 0 of record 25.
    pub name_0: Option<String>,
    /// Field 1 of record 25.
    pub weight_1: u64,
    /// Field 2 of record 25.
    pub enabled_2: Vec<String>,
    /// Field 3 of record 25.
    pub items_3: i64,
    /// Field 4 of record 25.
    pub label_4: Option<f64>,
    /// Field 5 of record 25.
    pub stamp_5: u32,
    /// A record nested in this one.
    pub nested: Record23,
    /// Records listed in this one.
    pub listed: Vec<Record20>,
}

/// Record 26 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record26 {
    /// Field 0 of record 26.
    pub weight_0: i64,
    /// Field 1 of record 26.
    pub enabled_1: Option<f64>,
    /// Field 2 of record 26.
    pub items_2: u32,
    /// Field 3 of record 26.
    pub label_3: f64,
    /// Field 4 of record 26.
    pub stamp_4: String,
    /// Field 5 of record 26.
    pub tags_5: bool,
    /// Field 6 of record 26.
    pub offset_6: Vec<u32>,
    /// A record nested in this one.
    pub nested: Record24,
}

/// Record 27 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record27 {
    /// Field 0 of record 27.
    pub enabled_0: f64,
    /// Field 1 of record 27.
    pub items_1: String,
    /// Field 2 of record 27.
    pub label_2: bool,
    /// Field 3 of record 27.
    pub stamp_3: Vec<u32>,
    /// Field 4 of record 27.
    pub tags_4: Option<String>,
    /// Field 5 of record 27.
    pub offset_5: u64,
    /// Field 6 of record 27.
    pub ratio_6: Vec<String>,
    /// Field 7 of record 27.
    pub parent_7: i64,
    /// A record nested in this one.
    pub nested: Record25,
}

/// Record 28 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record28 {
    /// Field 0 of record 28.
    pub items_0: Vec<u32>,
    /// Field 1 of record 28.
    pub label_1: Option<String>,
    /// Field 2 of record 28.
    pub stamp_2: u64,
    /// Field 3 of record 28.
    pub tags_3: Vec<String>,
    /// Field 4 of record 28.
    pub offset_4: i64,
    /// A record nested in this one.
    pub nested: Record26,
}

/// Record 29 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record29 {
    /// Field 0 of record 29.
    pub label_0: Vec<String>,
    /// Field 1 of record 29.
    pub stamp_1: i64,
    /// Field 2 of record 29.
    pub tags_2: Option<f64>,
    /// Field 3 of record 29.
    pub offset_3: u32,
    /// Field 4 of record 29.
    pub ratio_4: f64,
    /// Field 5 of record 29.
    pub parent_5: String,
    /// A record nested in this one.
    pub nested: Record27,
}

/// Record 30 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record30 {
    /// Field 0 of record 30.
    pub stamp_0: u32,
    /// Field 1 of record 30.
    pub tags_1: f64,
    /// Field 2 of record 30.
    pub offset_2: String,
    /// Field 3 of record 30.
    pub ratio_3: bool,
    /// Field 4 of record 30.
    pub parent_4: Vec<u32>,
    /// Field 5 of record 30.
    pub children_5: Option<String>,
    /// Field 6 of record 30.
    pub id_6: u64,
    /// A record nested in this one.
    pub nested: Record28,
    /// Records listed in this one.
    pub listed: Vec<Record25>,
}

/// Record 31 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record31 {
    /// Field 0 of record 31.
    pub tags_0: bool,
    /// Field 1 of record 31.
    pub offset_1: Vec<u32>,
    /// Field 2 of record 31.
    pub ratio_2: Option<String>,
    /// Field 3 of record 31.
    pub parent_3: u64,
    /// Field 4 of record 31.
    pub children_4: Vec<String>,
    /// Field 5 of record 31.
    pub id_5: i64,
    /// Field 6 of record 31.
    pub name_6: Option<f64>,
    /// Field 7 of record 31.
    pub weight_7: u32,
    /// A record nested in this one.
    pub nested: Record29,
}

/// Record 32 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record32 {
    /// Field 0 of record 32.
    pub offset_0: u64,
    /// Field 1 of record 32.
    pub ratio_1: Vec<String>,
    /// Field 2 of record 32.
    pub parent_2: i64,
    /// Field 3 of record 32.
    pub children_3: Option<f64>,
    /// Field 4 of record 32.
    pub id_4: u32,
    /// A record nested in this one.
    pub nested: Record30,
}

/// Record 33 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record33 {
    /// Field 0 of record 33.
    pub ratio_0: Option<f64>,
    /// Field 1 of record 33.
    pub parent_1: u32,
    /// Field 2 of record 33.
    pub children_2: f64,
    /// Field 3 of record 33.
    pub id_3: String,
    /// Field 4 of record 33.
    pub name_4: bool,
    /// Field 5 of record 33.
    pub weight_5: Vec<u32>,
    /// A record nested in this one.
    pub nested: Record31,
}

/// Record 34 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record34 {
    /// Field 0 of record 34.
    pub parent_0: String,
    /// Field 1 of record 34.
    pub children_1: bool,
    /// Field 2 of record 34.
    pub id_2: Vec<u32>,
    /// Field 3 of record 34.
    pub name_3: Option<String>,
    /// Field 4 of record 34.
    pub weight_4: u64,
    /// Field 5 of record 34.
    pub enabled_5: Vec<String>,
    /// Field 6 of record 34.
    pub items_6: i64,
    /// A record nested in this one.
    pub nested: Record32,
}

/// Record 35 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record35 {
    /// Field 0 of record 35.
    pub children_0: Option<String>,
    /// Field 1 of record 35.
    pub id_1: u64,
    /// Field 2 of record 35.
    pub name_2: Vec<String>,
    /// Field 3 of record 35.
    pub weight_3: i64,
    /// Field 4 of record 35.
    pub enabled_4: Option<f64>,
    /// Field 5 of record 35.
    pub items_5: u32,
    /// Field 6 of record 35.
    pub label_6: f64,
    /// Field 7 of record 35.
    pub stamp_7: String,
    /// A record nested in this one.
    pub nested: Record33,
    /// Records listed in this one.
    pub listed: Vec<Record30>,
}

/// Record 36 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record36 {
    /// Field 0 of record 36.
    pub id_0: i64,
    /// Field 1 of record 36.
    pub name_1: Option<f64>,
    /// Field 2 of record 36.
    pub weight_2: u32,
    /// Field 3 of record 36.
    pub enabled_3: f64,
    /// Field 4 of record 36.
    pub items_4: String,
    /// A record nested in this one.
    pub nested: Record34,
}

/// Record 37 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record37 {
    /// Field 0 of record 37.
    pub name_0: f64,
    /// Field 1 of record 37.
    pub weight_1: String,
    /// Field 2 of record 37.
    pub enabled_2: bool,
    /// Field 3 of record 37.
    pub items_3: Vec<u32>,
    /// Field 4 of record 37.
    pub label_4: Option<String>,
    /// Field 5 of record 37.
    pub stamp_5: u64,
    /// A record nested in this one.
    pub nested: Record35,
}

/// Record 38 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record38 {
    /// Field 0 of record 38.
    pub weight_0: Vec<u32>,
    /// Field 1 of record 38.
    pub enabled_1: Option<String>,
    /// Field 2 of record 38.
    pub items_2: u64,
    /// Field 3 of record 38.
    pub label_3: Vec<String>,
    /// Field 4 of record 38.
    pub stamp_4: i64,
    /// Field 5 of record 38.
    pub tags_5: Option<f64>,
    /// Field 6 of record 38.
    pub offset_6: u32,
    /// A record nested in this one.
    pub nested: Record36,
}

/// Record 39 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record39 {
    /// Field 0 of record 39.
    pub enabled_0: Vec<String>,
    /// Field 1 of record 39.
    pub items_1: i64,
    /// Field 2 of record 39.
    pub label_2: Option<f64>,
    /// Field 3 of record 39.
    pub stamp_3: u32,
    /// Field 4 of record 39.
    pub tags_4: f64,
    /// Field 5 of record 39.
    pub offset_5: String,
    /// Field 6 of record 39.
    pub ratio_6: bool,
    /// Field 7 of record 39.
    pub parent_7: Vec<u32>,
    /// A record nested in this one.
    pub nested: Record37,
}

/// Record 40 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record40 {
    /// Field 0 of record 40.
    pub items_0: u32,
    /// Field 1 of record 40.
    pub label_1: f64,
    /// Field 2 of record 40.
    pub stamp_2: String,
    /// Field 3 of record 40.
    pub tags_3: bool,
    /// Field 4 of record 40.
    pub offset_4: Vec<u32>,
    /// A record nested in this one.
    pub nested: Record38,
    /// Records listed in this one.
    pub listed: Vec<Record35>,
}

/// Record 41 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record41 {
    /// Field 0 of record 41.
    pub label_0: bool,
    /// Field 1 of record 41.
    pub stamp_1: Vec<u32>,
    /// Field 2 of record 41.
    pub tags_2: Option<String>,
    /// Field 3 of record 41.
    pub offset_3: u64,
    /// Field 4 of record 41.
    pub ratio_4: Vec<String>,
    /// Field 5 of record 41.
    pub parent_5: i64,
    /// A record nested in this one.
    pub nested: Record39,
}

/// Record 42 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record42 {
    /// Field 0 of record 42.
    pub stamp_0: u64,
    /// Field 1 of record 42.
    pub tags_1: Vec<String>,
    /// Field 2 of record 42.
    pub offset_2: i64,
    /// Field 3 of record 42.
    pub ratio_3: Option<f64>,
    /// Field 4 of record 42.
    pub parent_4: u32,
    /// Field 5 of record 42.
    pub children_5: f64,
    /// Field 6 of record 42.
    pub id_6: String,
    /// A record nested in this one.
    pub nested: Record40,
}

/// Record 43 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record43 {
    /// Field 0 of record 43.
    pub tags_0: Option<f64>,
    /// Field 1 of record 43.
    pub offset_1: u32,
    /// Field 2 of record 43.
    pub ratio_2: f64,
    /// Field 3 of record 43.
    pub parent_3: String,
    /// Field 4 of record 43.
    pub children_4: bool,
    /// Field 5 of record 43.
    pub id_5: Vec<u32>,
    /// Field 6 of record 43.
    pub name_6: Option<String>,
    /// Field 7 of record 43.
    pub weight_7: u64,
    /// A record nested in this one.
    pub nested: Record41,
}

/// Record 44 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record44 {
    /// Field 0 of record 44.
    pub offset_0: String,
    /// Field 1 of record 44.
    pub ratio_1: bool,
    /// Field 2 of record 44.
    pub parent_2: Vec<u32>,
    /// Field 3 of record 44.
    pub children_3: Option<String>,
    /// Field 4 of record 44.
    pub id_4: u64,
    /// A record nested in this one.
    pub nested: Record42,
}

/// Record 45 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record45 {
    /// Field 0 of record 45.
    pub ratio_0: Option<String>,
    /// Field 1 of record 45.
    pub parent_1: u64,
    /// Field 2 of record 45.
    pub children_2: Vec<String>,
    /// Field 3 of record 45.
    pub id_3: i64,
    /// Field 4 of record 45.
    pub name_4: Option<f64>,
    /// Field 5 of record 45.
    pub weight_5: u32,
    /// A record nested in this one.
    pub nested: Record43,
    /// Records listed in this one.
    pub listed: Vec<Record40>,
}

/// Record 46 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record46 {
    /// Field 0 of record 46.
    pub parent_0: i64,
    /// Field 1 of record 46.
    pub children_1: Option<f64>,
    /// Field 2 of record 46.
    pub id_2: u32,
    /// Field 3 of record 46.
    pub name_3: f64,
    /// Field 4 of record 46.
    pub weight_4: String,
    /// Field 5 of record 46.
    pub enabled_5: bool,
    /// Field 6 of record 46.
    pub items_6: Vec<u32>,
    /// A record nested in this one.
    pub nested: Record44,
}

/// Record 47 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record47 {
    /// Field 0 of record 47.
    pub children_0: f64,
    /// Field 1 of record 47.
    pub id_1: String,
    /// Field 2 of record 47.
    pub name_2: bool,
    /// Field 3 of record 47.
    pub weight_3: Vec<u32>,
    /// Field 4 of record 47.
    pub enabled_4: Option<String>,
    /// Field 5 of record 47.
    pub items_5: u64,
    /// Field 6 of record 47.
    pub label_6: Vec<String>,
    /// Field 7 of record 47.
    pub stamp_7: i64,
    /// A record nested in this one.
    pub nested: Record45,
}

/// Record 48 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record48 {
    /// Field 0 of record 48.
    pub id_0: Vec<u32>,
    /// Field 1 of record 48.
    pub name_1: Option<String>,
    /// Field 2 of record 48.
    pub weight_2: u64,
    /// Field 3 of record 48.
    pub enabled_3: Vec<String>,
    /// Field 4 of record 48.
    pub items_4: i64,
    /// A record nested in this one.
    pub nested: Record46,
}

/// Record 49 of the fifty: fields of every common kind, some nested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Record49 {
    /// Field 0 of record 49.
    pub name_0: Vec<String>,
    /// Field 1 of record 49.
    pub weight_1: i64,
    /// Field 2 of record 49.
    pub enabled_2: Option<f64>,
    /// Field 3 of record 49.
    pub items_3: u32,
    /// Field 4 of record 49.
    pub label_4: f64,
    /// Field 5 of record 49.
    pub stamp_5: String,
    /// A record nested in this one.
    pub nested: Record47,
}
