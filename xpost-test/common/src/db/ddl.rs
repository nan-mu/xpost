//! Read the statement and column inventory from the canonical Protocol V1 DDL.

use anyhow::{Context, Result, bail, ensure};
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
};

pub(super) const XPOST_EXEC_CONFIGS: [&str; 3] = [
    "aot_exec_bench_config",
    "jit_exec_bench_config",
    "rbpf_exec_bench_config",
];

pub(super) const SQL: &str = include_str!("../../../sql/protocol_v1.sql");

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Column {
    pub name: String,
    pub data_type: String,
    pub not_null: bool,
}

pub(super) struct Ddl {
    pub tables: BTreeMap<&'static str, TableDefinition>,
    pub statements: Vec<Statement>,
}

#[derive(Default)]
pub(super) struct TableDefinition {
    pub columns: Vec<Column>,
    pub primary_key: Vec<String>,
    pub foreign_keys: Vec<ForeignKey>,
    pub checks: Vec<RequiredCheck>,
    pub workload_allowlist: BTreeSet<String>,
    pub write_trigger: Option<String>,
}

pub(super) struct RequiredCheck {
    pub columns: Vec<String>,
    pub byte_length: Option<ByteLength>,
}

#[derive(PartialEq, Eq)]
pub(super) struct ByteLength {
    column: String,
    length: String,
    comparison: &'static str,
}

impl ByteLength {
    pub fn parse(check: &str) -> Option<Self> {
        // PostgreSQL adds parentheses, casts on integer literals, and
        // constraint attributes when deparsing a CHECK.
        let check = check.strip_suffix(" [unvalidated]").unwrap_or(check);
        let check = check.strip_suffix(" NOT VALID").unwrap_or(check);
        let check = check.strip_suffix(" NO INHERIT").unwrap_or(check);
        let compact: String = check.chars().filter(|c| !c.is_ascii_whitespace()).collect();
        let expression = compact.strip_prefix("CHECK")?;
        let split = expression.find(['<', '>', '='])?;
        let (left, right) = expression.split_at(split);
        let (comparison, reverse) = [
            ("<=", ">="),
            (">=", "<="),
            ("<>", "<>"),
            ("<", ">"),
            (">", "<"),
            ("=", "="),
        ]
        .into_iter()
        .find(|(op, _)| right.starts_with(op))?;
        let length_of = |value: &str| {
            // PostgreSQL can widen octet_length for comparison with a large integer.
            let value = value
                .strip_suffix("::numeric")
                .or_else(|| value.strip_suffix("::bigint"))
                .unwrap_or(value)
                .trim_matches(['(', ')']);
            value
                .strip_prefix("pg_catalog.")
                .unwrap_or(value)
                .strip_prefix("octet_length(")
                .filter(|column| identifier(column))
                .map(str::to_owned)
        };
        let left = left.trim_matches(['(', ')']);
        let right = right[comparison.len()..].trim_matches(['(', ')']);
        let (column, operand, comparison) = if let Some(column) = length_of(left) {
            (column, right, comparison)
        } else {
            (length_of(right)?, left, reverse)
        };
        let length = match operand.split_once("::") {
            Some((value, "smallint" | "integer" | "bigint" | "numeric")) => {
                integer_literal(value.trim_matches('\''))?
            }
            None if comparison == "=" && identifier(operand) => operand,
            None => integer_literal(operand)?,
            _ => return None,
        }
        .to_owned();
        Some(Self {
            column,
            length,
            comparison,
        })
    }

    pub fn rejects_length_required_by(&self, canonical: &Self) -> bool {
        if self.column != canonical.column || canonical.comparison != "=" {
            return false;
        }
        let Ok(required) = canonical.length.parse::<i128>() else {
            return false;
        };
        let ordering = match self.length.parse::<i128>() {
            Ok(limit) => required.cmp(&limit),
            // Every integer outside i128 lies outside the required length.
            // An artifact-size column operand has no fixed order.
            Err(_) => match integer_literal(&self.length) {
                Some(limit) if limit.starts_with('-') => Ordering::Greater,
                Some(_) => Ordering::Less,
                None => return false,
            },
        };
        match ordering {
            Ordering::Less => matches!(self.comparison, "=" | ">" | ">="),
            Ordering::Equal => matches!(self.comparison, "<" | ">" | "<>"),
            Ordering::Greater => matches!(self.comparison, "=" | "<" | "<="),
        }
    }
}

impl std::fmt::Display for ByteLength {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "octet_length({}) {} {}",
            self.column, self.comparison, self.length
        )
    }
}

fn integer_literal(value: &str) -> Option<&str> {
    let digits = value.strip_prefix(['-', '+']).unwrap_or(value);
    (!digits.is_empty() && digits.bytes().all(|c| c.is_ascii_digit())).then_some(value)
}

fn identifier(value: &str) -> bool {
    value.starts_with(|ch: char| ch.is_ascii_lowercase() || ch == '_')
        && value
            .bytes()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == b'_')
}

pub(super) struct ForeignKey {
    pub columns: String,
    pub target: String,
}

pub(super) struct Statement {
    pub sql: &'static str,
    pub name: &'static str,
    pub global: bool,
    index: Option<&'static str>,
}

impl Ddl {
    pub fn load() -> Result<Self> {
        let (_, body) = SQL.split_once("\nBEGIN;\n").context("find DDL start")?;
        let body = body
            .trim_end()
            .strip_suffix("\nCOMMIT;")
            .context("find DDL end")?;
        let mut tables = BTreeMap::new();
        let mut statements = Vec::new();
        let mut remainder = body;
        while let Some(end) = statement_end(remainder) {
            let (sql, rest) = remainder.split_at(end);
            remainder = rest;
            let sql = sql
                .lines()
                .skip_while(|line| line.trim().is_empty() || line.starts_with("--"))
                .next()
                .map_or("", |line| &sql[sql.find(line).unwrap()..]);
            let table = sql.starts_with("CREATE TABLE ");
            let global = sql.starts_with("CREATE FUNCTION ") || sql.starts_with("CREATE DOMAIN ");
            let index = sql
                .strip_prefix("CREATE UNIQUE INDEX ")
                .and_then(|s| s.split_whitespace().next());
            let relation = if index.is_some() || sql.starts_with("CREATE TRIGGER ") {
                sql.split_once(" ON release.").map(|(_, name)| name)
            } else {
                sql.split_once(" release.").map(|(_, name)| name)
            };
            ensure!(
                table
                    || global
                    || index.is_some()
                    || sql.starts_with("CREATE TRIGGER ")
                    || sql.starts_with("ALTER TABLE "),
                "unsupported statement in Protocol V1 DDL"
            );
            let name = relation
                .and_then(|s| s.split([' ', '(', '\n', ';']).next())
                .filter(|s| {
                    !s.is_empty()
                        && s.bytes()
                            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
                })
                .context("read Protocol V1 object name")?;
            if table {
                let definition = table_definition(name, sql)
                    .with_context(|| format!("read Protocol V1 definition for release.{name}"))?;
                ensure!(
                    tables.insert(name, definition).is_none(),
                    "duplicate Protocol V1 table {name}"
                );
            }
            if sql.starts_with("ALTER TABLE ") {
                let (_, check) = sql
                    .split_once(" ADD CHECK")
                    .context("read Protocol V1 ALTER TABLE")?;
                let table = tables
                    .get_mut(name)
                    .context("find altered Protocol V1 table")?;
                table
                    .checks
                    .push(required_check(check.trim_end_matches(';'), &table.columns)?);
            }
            if let Some(trigger) = sql.strip_prefix("CREATE TRIGGER ") {
                let (_, clause) = trigger
                    .split_once(' ')
                    .context("read Protocol V1 trigger")?;
                let table = tables
                    .get_mut(name)
                    .context("find Protocol V1 trigger table")?;
                // PostgreSQL deparses trigger events in a fixed order.
                table.write_trigger = Some(
                    clause
                        .trim_end()
                        .trim_end_matches(';')
                        .replace("BEFORE UPDATE OR DELETE ON ", "BEFORE DELETE OR UPDATE ON "),
                );
            }
            statements.push(Statement {
                sql,
                name,
                global,
                index,
            });
        }
        ensure!(remainder.trim().is_empty(), "unterminated Protocol V1 DDL");
        Ok(Self { tables, statements })
    }
}

impl Statement {
    pub fn shadow(&self, prefix: &str) -> String {
        let sql = self.sql.replace("release.", &format!("release.{prefix}"));
        match self.index {
            Some(index) => sql.replacen(index, &format!("{prefix}{index}"), 1),
            None => sql,
        }
    }
}

fn statement_end(sql: &str) -> Option<usize> {
    let mut dollar = false;
    let mut end = 0;
    for line in sql.split_inclusive('\n') {
        end += line.len();
        if line.starts_with("--") {
            continue;
        }
        if line.matches("$$").count() % 2 == 1 {
            dollar = !dollar;
        }
        if !dollar && line.trim_end().ends_with(';') {
            return Some(end);
        }
    }
    None
}

fn table_definition(name: &str, sql: &str) -> Result<TableDefinition> {
    let (_, body) = sql.split_once('(').context("find table body")?;
    let body = body
        .trim_end()
        .strip_suffix(");")
        .context("find table end")?;
    let body = body
        .lines()
        .map(without_comment)
        .collect::<Vec<_>>()
        .join("\n");
    let mut depth = 0_i32;
    let mut quoted = false;
    let mut start = 0;
    let mut items = Vec::new();
    for (idx, ch) in body.char_indices() {
        match ch {
            '\'' => quoted = !quoted,
            '(' | '[' if !quoted => depth += 1,
            ')' | ']' if !quoted => depth -= 1,
            ',' if !quoted && depth == 0 => {
                items.push(body[start..idx].trim());
                start = idx + 1;
            }
            _ => {}
        }
    }
    ensure!(depth == 0 && !quoted, "unbalanced table definition");
    items.push(body[start..].trim());
    let mut table = TableDefinition::default();
    for &item in &items {
        if let Some(key) = item
            .strip_prefix("PRIMARY KEY(")
            .and_then(|s| s.strip_suffix(')'))
        {
            table
                .primary_key
                .extend(key.split(',').map(|c| c.trim().to_owned()));
            continue;
        }
        let (name, rest) = item.split_once([' ', '(']).context("read table item")?;
        if matches!(name, "CHECK" | "FOREIGN" | "UNIQUE") {
            if let Some(key) = item.strip_prefix("FOREIGN KEY") {
                let (columns, target) =
                    key.split_once(" REFERENCES ").context("read foreign key")?;
                table.foreign_keys.push(ForeignKey {
                    columns: columns.trim().to_owned(),
                    target: target.to_owned(),
                });
            }
            continue;
        }
        if !name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        {
            bail!("unsupported column definition {name}");
        }
        let (data_type, clauses) = rest.split_once(' ').unwrap_or((rest, ""));
        let data_type = match data_type {
            "timestamptz" => "timestamp with time zone",
            other => other,
        };
        if clauses.starts_with("PRIMARY KEY") {
            table.primary_key.push(name.to_owned());
        }
        if let Some((_, target)) = rest.split_once(" REFERENCES ") {
            table.foreign_keys.push(ForeignKey {
                columns: format!("({name})"),
                target: target.to_owned(),
            });
        }
        table.columns.push(Column {
            name: name.to_owned(),
            data_type: data_type.to_owned(),
            not_null: clauses.starts_with("NOT NULL") || clauses.starts_with("PRIMARY KEY"),
        });
    }
    for column in &mut table.columns {
        column.not_null |= table.primary_key.contains(&column.name);
    }
    let exec_config = name == "hal_exec_bench_config" || XPOST_EXEC_CONFIGS.contains(&name);
    for item in items {
        let Some((prefix, expression)) = item.split_once("CHECK") else {
            continue;
        };
        let check = required_check(expression, &table.columns)?;
        if exec_config && check.columns == ["workload"] {
            table.workload_allowlist = workload_values(&item[prefix.len()..])
                .context("parse EXB2 workload CHECK in Protocol V1 DDL")?
                .into_iter()
                .map(str::to_owned)
                .collect();
        }
        table.checks.push(check);
    }
    ensure!(
        !exec_config || !table.workload_allowlist.is_empty(),
        "missing EXB2 workload allowlist in Protocol V1 DDL"
    );
    Ok(table)
}

fn required_check(check: &str, columns: &[Column]) -> Result<RequiredCheck> {
    let identifiers: Vec<_> = check
        .split('\'')
        .step_by(2)
        .flat_map(|expr| expr.split(|c: char| !c.is_ascii_alphanumeric() && c != '_'))
        .collect();
    let mut names: Vec<_> = columns
        .iter()
        .filter(|column| identifiers.contains(&column.name.as_str()))
        .map(|column| column.name.clone())
        .collect();
    names.sort_unstable();
    let byte_length = ByteLength::parse(&format!("CHECK{check}"));
    ensure!(
        !identifiers.contains(&"octet_length") || byte_length.is_some(),
        "unsupported Protocol V1 byte-length predicate {check}"
    );
    Ok(RequiredCheck {
        columns: names,
        byte_length,
    })
}

// The canonical DDL uses single-quoted string literals and line comments.
// Adjacent quote bytes toggle twice, which keeps escaped quotes inside a literal.
fn without_comment(line: &str) -> &str {
    let mut quoted = false;
    for (index, bytes) in line.as_bytes().windows(2).enumerate() {
        if bytes[0] == b'\'' {
            quoted = !quoted;
        } else if !quoted && bytes == b"--" {
            return &line[..index];
        }
    }
    line
}

// PostgreSQL deparses a literal IN list as equality with ANY over an array.
// Limit equivalence to this form and compare values without evaluating SQL.
pub(super) fn workload_values(check: &str) -> Option<BTreeSet<&str>> {
    let check = check.trim().strip_prefix("CHECK")?;
    let start = check.find('\'')?;
    let (operator, list) = check.split_at(start);
    let operator: String = operator
        .chars()
        .filter(|c| !c.is_ascii_whitespace() && *c != '(')
        .collect();
    let list = match operator.as_str() {
        "workloadIN" => list.trim_end_matches(|c: char| c == ')' || c.is_ascii_whitespace()),
        "workload=ANYARRAY[" => {
            let (values, tail) = list.split_once(']')?;
            let tail = tail.trim_start();
            let tail = tail.strip_prefix("::text[]").unwrap_or(tail);
            if !tail.chars().all(|c| c == ')' || c.is_ascii_whitespace()) {
                return None;
            }
            values
        }
        _ => return None,
    };
    list.split(',')
        .map(|item| {
            let item = item.trim();
            let item = match item.split_once("::") {
                Some((literal, cast)) if cast.trim() == "text" => literal.trim_end(),
                Some(_) => return None,
                None => item,
            };
            let value = item.strip_prefix('\'')?.strip_suffix('\'')?;
            (!value.is_empty()
                && value
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'))
            .then_some(value)
        })
        .collect()
}
