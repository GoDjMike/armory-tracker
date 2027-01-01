use rusqlite::types::Value as SqlValue;
use serde_json::Value;

use crate::error::{AppError, AppResult};
use crate::models::{FilterCondition, FilterRuleGroup, FilterRuleNode};

const MAX_AST_DEPTH: usize = 16;

#[derive(Debug, Clone, Copy)]
enum FieldType {
    Text,
    Integer,
    Real,
    Bool,
}

fn resolve_asset_column(field: &str, alias: &str) -> AppResult<(String, FieldType)> {
    let (col, ftype) = match field {
        "id" => ("id", FieldType::Text),
        "asset_tag" => ("asset_tag", FieldType::Text),
        "barcode_value" => ("barcode_value", FieldType::Text),
        "serial_number" => ("serial_number", FieldType::Text),
        "category" => ("category", FieldType::Text),
        "subcategory" => ("subcategory", FieldType::Text),
        "manufacturer_id" => ("manufacturer_id", FieldType::Text),
        "manufacturer_name" => ("manufacturer_name", FieldType::Text),
        "model" => ("model", FieldType::Text),
        "caliber_id" => ("caliber_id", FieldType::Text),
        "caliber_name" => ("caliber_name", FieldType::Text),
        "action_type" => ("action_type", FieldType::Text),
        "barrel_length_in" => ("barrel_length_in", FieldType::Real),
        "overall_length_in" => ("overall_length_in", FieldType::Real),
        "weight_oz" => ("weight_oz", FieldType::Real),
        "finish" => ("finish", FieldType::Text),
        "site_id" => ("site_id", FieldType::Text),
        "location_id" => ("location_id", FieldType::Text),
        "status" => ("status", FieldType::Text),
        "condition" => ("condition", FieldType::Text),
        "round_count" => ("round_count", FieldType::Integer),
        "assigned_user_id" => ("assigned_user_id", FieldType::Text),
        "assigned_user_name" => ("assigned_user_name", FieldType::Text),
        "blueprint_id" => ("blueprint_id", FieldType::Text),
        "nfa_regulated" => ("nfa_regulated", FieldType::Bool),
        "nfa_tax_stamp" => ("nfa_tax_stamp", FieldType::Text),
        "acquisition_date" => ("acquisition_date", FieldType::Text),
        "acquisition_cost" => ("acquisition_cost", FieldType::Real),
        "last_cleaned_at" => ("last_cleaned_at", FieldType::Text),
        "last_inspected_at" => ("last_inspected_at", FieldType::Text),
        "notes" => ("notes", FieldType::Text),
        "created_at" => ("created_at", FieldType::Text),
        "updated_at" => ("updated_at", FieldType::Text),
        "site_name" => return Ok(("s.name".to_string(), FieldType::Text)),
        other => {
            return Err(AppError::Validation(format!(
                "Unsupported filter field '{other}'"
            )))
        }
    };
    if alias.is_empty() {
        Ok((col.to_string(), ftype))
    } else {
        Ok((format!("{alias}.{col}"), ftype))
    }
}

fn json_to_sql_value(val: &Value, ftype: FieldType) -> AppResult<SqlValue> {
    match ftype {
        FieldType::Bool => match val {
            Value::Bool(b) => Ok(SqlValue::Integer(if *b { 1 } else { 0 })),
            Value::Number(n) => Ok(SqlValue::Integer(if n.as_i64().unwrap_or(0) != 0 {
                1
            } else {
                0
            })),
            Value::String(s) => {
                let low = s.trim().to_lowercase();
                Ok(SqlValue::Integer(
                    if matches!(low.as_str(), "true" | "1" | "yes") {
                        1
                    } else {
                        0
                    },
                ))
            }
            Value::Null => Ok(SqlValue::Null),
            _ => Err(AppError::Validation("Expected boolean value".to_string())),
        },
        FieldType::Integer => match val {
            Value::Number(n) => {
                if let Some(i) = n.as_i64() {
                    Ok(SqlValue::Integer(i))
                } else if let Some(f) = n.as_f64() {
                    Ok(SqlValue::Integer(f as i64))
                } else {
                    Err(AppError::Validation("Invalid integer value".to_string()))
                }
            }
            Value::String(s) => {
                let i = s.trim().parse::<i64>().map_err(|_| {
                    AppError::Validation(format!("Expected integer value, got '{s}'"))
                })?;
                Ok(SqlValue::Integer(i))
            }
            Value::Null => Ok(SqlValue::Null),
            _ => Err(AppError::Validation("Expected integer value".to_string())),
        },
        FieldType::Real => match val {
            Value::Number(n) => n
                .as_f64()
                .map(SqlValue::Real)
                .ok_or_else(|| AppError::Validation("Invalid numeric value".to_string())),
            Value::String(s) => {
                let f = s.trim().parse::<f64>().map_err(|_| {
                    AppError::Validation(format!("Expected numeric value, got '{s}'"))
                })?;
                Ok(SqlValue::Real(f))
            }
            Value::Null => Ok(SqlValue::Null),
            _ => Err(AppError::Validation("Expected numeric value".to_string())),
        },
        FieldType::Text => match val {
            Value::String(s) => Ok(SqlValue::Text(s.clone())),
            Value::Number(n) => Ok(SqlValue::Text(n.to_string())),
            Value::Bool(b) => Ok(SqlValue::Text(b.to_string())),
            Value::Null => Ok(SqlValue::Null),
            _ => Err(AppError::Validation("Expected scalar text value".to_string())),
        },
    }
}

pub fn compile_filter_group(
    group: &FilterRuleGroup,
    alias: &str,
    params: &mut Vec<SqlValue>,
) -> AppResult<String> {
    compile_group_inner(group, alias, params, 0)
}

fn compile_group_inner(
    group: &FilterRuleGroup,
    alias: &str,
    params: &mut Vec<SqlValue>,
    depth: usize,
) -> AppResult<String> {
    if depth > MAX_AST_DEPTH {
        return Err(AppError::Validation(
            "Filter rule nesting exceeds maximum depth".to_string(),
        ));
    }

    let joiner = match group.op.trim().to_uppercase().as_str() {
        "AND" => " AND ",
        "OR" => " OR ",
        other => {
            return Err(AppError::Validation(format!(
                "Invalid filter logical operator '{other}'; expected AND or OR"
            )))
        }
    };

    if group.rules.is_empty() {
        return Ok("1=1".to_string());
    }

    let mut clauses = Vec::with_capacity(group.rules.len());
    for node in &group.rules {
        let clause = match node {
            FilterRuleNode::Condition(cond) => compile_condition(cond, alias, params)?,
            FilterRuleNode::Group(sub) => compile_group_inner(sub, alias, params, depth + 1)?,
        };
        clauses.push(clause);
    }

    Ok(format!("({})", clauses.join(joiner)))
}

fn compile_condition(
    cond: &FilterCondition,
    alias: &str,
    params: &mut Vec<SqlValue>,
) -> AppResult<String> {
    let (col, ftype) = resolve_asset_column(cond.field.trim(), alias)?;
    let cmp = cond.cmp.trim().to_lowercase();

    match cmp.as_str() {
        "is_null" => Ok(format!("({col} IS NULL OR {col} = '')")),
        "not_null" => Ok(format!("({col} IS NOT NULL AND {col} != '')")),
        "eq" | "neq" | "gt" | "gte" | "lt" | "lte" => {
            let op = match cmp.as_str() {
                "eq" => "=",
                "neq" => "!=",
                "gt" => ">",
                "gte" => ">=",
                "lt" => "<",
                "lte" => "<=",
                _ => unreachable!(),
            };
            let v = json_to_sql_value(&cond.value, ftype)?;
            params.push(v);
            let idx = params.len();
            if matches!(ftype, FieldType::Text) && matches!(cmp.as_str(), "eq" | "neq") {
                Ok(format!("LOWER(COALESCE({col}, '')) {op} LOWER(?{idx})"))
            } else {
                Ok(format!("{col} {op} ?{idx}"))
            }
        }
        "contains" => {
            let needle = match &cond.value {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                _ => {
                    return Err(AppError::Validation(
                        "'contains' operator requires a text value".to_string(),
                    ))
                }
            };
            params.push(SqlValue::Text(format!("%{needle}%")));
            let idx = params.len();
            Ok(format!("LOWER(COALESCE({col}, '')) LIKE LOWER(?{idx})"))
        }
        "in" | "not_in" => {
            let items: Vec<Value> = match &cond.value {
                Value::Array(arr) => arr.clone(),
                Value::String(s) => s
                    .split(',')
                    .map(|p| p.trim())
                    .filter(|p| !p.is_empty())
                    .map(|p| Value::String(p.to_string()))
                    .collect(),
                other => vec![other.clone()],
            };

            if items.is_empty() {
                return Ok(if cmp == "in" {
                    "1=0".to_string()
                } else {
                    "1=1".to_string()
                });
            }

            let mut placeholders = Vec::with_capacity(items.len());
            for item in &items {
                let v = json_to_sql_value(item, ftype)?;
                params.push(v);
                let idx = params.len();
                if matches!(ftype, FieldType::Text) {
                    placeholders.push(format!("LOWER(?{idx})"));
                } else {
                    placeholders.push(format!("?{idx}"));
                }
            }
            let kw = if cmp == "in" { "IN" } else { "NOT IN" };
            if matches!(ftype, FieldType::Text) {
                Ok(format!(
                    "LOWER(COALESCE({col}, '')) {kw} ({})",
                    placeholders.join(", ")
                ))
            } else {
                Ok(format!("{col} {kw} ({})", placeholders.join(", ")))
            }
        }
        other => Err(AppError::Validation(format!(
            "Unsupported filter comparator '{other}'"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_nested_filter_ast_compilation_and_injection_defense() {
        let ast = FilterRuleGroup {
            op: "AND".to_string(),
            rules: vec![
                FilterRuleNode::Condition(FilterCondition {
                    field: "category".to_string(),
                    cmp: "eq".to_string(),
                    value: json!("rifle"),
                }),
                FilterRuleNode::Condition(FilterCondition {
                    field: "barrel_length_in".to_string(),
                    cmp: "gt".to_string(),
                    value: json!("9.0"),
                }),
                FilterRuleNode::Group(FilterRuleGroup {
                    op: "OR".to_string(),
                    rules: vec![
                        FilterRuleNode::Condition(FilterCondition {
                            field: "site_id".to_string(),
                            cmp: "in".to_string(),
                            value: json!(["site-a", "site-b"]),
                        }),
                        FilterRuleNode::Condition(FilterCondition {
                            field: "nfa_regulated".to_string(),
                            cmp: "eq".to_string(),
                            value: json!(true),
                        }),
                    ],
                }),
            ],
        };

        let mut params = Vec::new();
        let sql = compile_filter_group(&ast, "a", &mut params).unwrap();
        assert!(sql.contains("a.barrel_length_in > ?2"));
        assert!(sql.contains("IN (LOWER(?3), LOWER(?4))"));
        assert_eq!(params.len(), 5);
        assert_eq!(params[1], SqlValue::Real(9.0));
        assert_eq!(params[4], SqlValue::Integer(1));

        // Reject arbitrary SQL injection in field identifier
        let bad = FilterRuleGroup {
            op: "AND".to_string(),
            rules: vec![FilterRuleNode::Condition(FilterCondition {
                field: "id; DROP TABLE assets; --".to_string(),
                cmp: "eq".to_string(),
                value: json!("x"),
            })],
        };
        let mut p2 = Vec::new();
        assert!(compile_filter_group(&bad, "a", &mut p2).is_err());
    }
}
