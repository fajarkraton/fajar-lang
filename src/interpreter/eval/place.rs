//! Places: the variables, and the parts of variables, that can be changed.
//!
//! Values in the interpreter are plain values. A struct holds its fields and
//! an array its elements; nothing refers to a part of another value. An
//! assignment to `grid[i][j]` or `o.a.b`, and a method that changes its
//! receiver, therefore work on the variable at the root: the part is changed
//! inside the variable itself. A [`Place`] names that variable and the path
//! from it to the part.
//!
//! Before this module existed the interpreter stored a changed value back
//! only when the target was a plain name, or one field or one element of a
//! plain name. Everything deeper (`o.a.b = x`, `g[i][j] = x`, `ps[i].v = x`,
//! a `&mut self` method, `xs.push(v)` as a statement) changed a copy and
//! dropped it without an error (HONEST_AUDIT_V37 interp-vm-1, interp-vm-3).

use std::sync::Arc;

use crate::interpreter::value::Value;
use crate::parser::ast::Expr;

use super::{EvalError, Interpreter, RuntimeError};

/// One step from a value to one of its parts. Names are borrowed from the
/// expression the place was resolved from.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum PlaceStep<'e> {
    /// The field of a struct.
    Field(&'e str),
    /// The element of an array.
    Index(i64),
}

/// A variable and the path from it to the part that is read or written.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Place<'e> {
    /// Name of the variable at the root.
    root: &'e str,
    /// Steps from the root to the part; empty for the variable itself.
    path: Vec<PlaceStep<'e>>,
}

impl<'e> Place<'e> {
    /// The place of the variable `name` itself.
    fn variable(name: &'e str) -> Self {
        Place {
            root: name,
            path: Vec::new(),
        }
    }

    /// The place one `step` further down.
    fn then(mut self, step: PlaceStep<'e>) -> Self {
        self.path.push(step);
        self
    }
}

/// The error for a field that a struct does not have.
fn no_such_field(struct_name: &str, field: &str) -> RuntimeError {
    RuntimeError::TypeError(format!("struct '{struct_name}' has no field '{field}'"))
}

/// The error for an array index outside `0..length`.
fn out_of_bounds(index: i64, length: usize) -> RuntimeError {
    RuntimeError::IndexOutOfBounds {
        index,
        collection: "array".into(),
        length,
    }
}

/// Follows `path` from `value` and returns the part it leads to.
fn part<'v>(mut value: &'v Value, path: &[PlaceStep<'_>]) -> Result<&'v Value, RuntimeError> {
    for step in path {
        value = match (value, step) {
            (Value::Struct { name, fields }, PlaceStep::Field(field)) => fields
                .get(*field)
                .ok_or_else(|| no_such_field(name, field))?,
            (Value::Array(items), PlaceStep::Index(index)) => items
                .get(*index as usize)
                .ok_or_else(|| out_of_bounds(*index, items.len()))?,
            _ => return Err(RuntimeError::InvalidAssignTarget),
        };
    }
    Ok(value)
}

/// Follows `path` from `value` and returns the part it leads to, for
/// writing. A shared array on the way is copied first, so that other
/// holders of it keep their value.
fn part_mut<'v>(
    mut value: &'v mut Value,
    path: &[PlaceStep<'_>],
) -> Result<&'v mut Value, RuntimeError> {
    for step in path {
        value = match (value, step) {
            (Value::Struct { name, fields }, PlaceStep::Field(field)) => fields
                .get_mut(*field)
                .ok_or_else(|| no_such_field(name, field))?,
            (Value::Array(items), PlaceStep::Index(index)) => {
                let length = items.len();
                Arc::make_mut(items)
                    .get_mut(*index as usize)
                    .ok_or_else(|| out_of_bounds(*index, length))?
            }
            _ => return Err(RuntimeError::InvalidAssignTarget),
        };
    }
    Ok(value)
}

/// Stores `new` in the part of `root` that `path` leads to.
///
/// The last step may name a struct field that does not exist yet: a plain
/// assignment adds it, as it always did.
fn store(root: &mut Value, path: &[PlaceStep<'_>], new: Value) -> Result<(), RuntimeError> {
    let Some((last, parents)) = path.split_last() else {
        *root = new;
        return Ok(());
    };
    match (part_mut(root, parents)?, last) {
        (Value::Struct { fields, .. }, PlaceStep::Field(field)) => {
            fields.insert((*field).to_string(), new);
            Ok(())
        }
        (Value::Array(items), PlaceStep::Index(index)) => {
            let length = items.len();
            let slot = Arc::make_mut(items)
                .get_mut(*index as usize)
                .ok_or_else(|| out_of_bounds(*index, length))?;
            *slot = new;
            Ok(())
        }
        _ => Err(RuntimeError::InvalidAssignTarget),
    }
}

impl Interpreter {
    /// Evaluates `expr` as `eval_expr` does and also returns the place of its
    /// value, when `expr` names a variable, a struct field or an array
    /// element of one. Index expressions are evaluated once.
    ///
    /// A call, a literal or any other computed value has no place: a change
    /// to it cannot be stored anywhere.
    pub(super) fn eval_place_expr<'e>(
        &mut self,
        expr: &'e Expr,
    ) -> Result<(Value, Option<Place<'e>>), EvalError> {
        match expr {
            Expr::Ident { name, .. } => Ok((self.eval_ident(name)?, Some(Place::variable(name)))),
            Expr::Grouped { expr, .. } => self.eval_place_expr(expr),
            Expr::Field { object, field, .. } => {
                let (object, place) = self.eval_place_expr(object)?;
                let value = Self::field_of(&object, field)?;
                let place = match object {
                    Value::Struct { .. } => place.map(|p| p.then(PlaceStep::Field(field))),
                    _ => None,
                };
                Ok((value, place))
            }
            Expr::Index {
                object,
                index,
                span,
            } => {
                let (object, place) = self.eval_place_expr(object)?;
                let index = self.eval_expr(index)?;
                let value = Self::index_of(&object, &index).map_err(|e| match e {
                    EvalError::Runtime(re) => re.with_span(*span),
                    other => other,
                })?;
                let place = match (&object, &index) {
                    (Value::Array(_), Value::Int(i)) => place.map(|p| p.then(PlaceStep::Index(*i))),
                    _ => None,
                };
                Ok((value, place))
            }
            other => Ok((self.eval_expr(other)?, None)),
        }
    }

    /// Resolves the target of an assignment to a place. Index expressions
    /// are evaluated, left to right; no value is read.
    ///
    /// A target that is not a variable or a part of one (`make().x`,
    /// `f()[0]`) is an error: the assigned value could not be stored
    /// anywhere, and used to be dropped silently.
    pub(super) fn target_place<'e>(&mut self, target: &'e Expr) -> Result<Place<'e>, EvalError> {
        match target {
            Expr::Ident { name, .. } => Ok(Place::variable(name)),
            Expr::Grouped { expr, .. } => self.target_place(expr),
            Expr::Field { object, field, .. } => {
                Ok(self.target_place(object)?.then(PlaceStep::Field(field)))
            }
            Expr::Index { object, index, .. } => {
                let place = self.target_place(object)?;
                match self.eval_expr(index)? {
                    Value::Int(i) => Ok(place.then(PlaceStep::Index(i))),
                    _ => Err(RuntimeError::InvalidAssignTarget.into()),
                }
            }
            _ => Err(RuntimeError::InvalidAssignTarget.into()),
        }
    }

    /// Returns the current value at `place`.
    pub(super) fn read_place(&self, place: &Place<'_>) -> Result<Value, EvalError> {
        let root = self.eval_ident(place.root)?;
        Ok(part(&root, &place.path)?.clone())
    }

    /// Stores `value` at `place`, inside the variable at its root.
    pub(super) fn write_place(&self, place: &Place<'_>, value: Value) -> Result<(), EvalError> {
        let stored = self
            .env
            .lock()
            .expect("env lock")
            .update(place.root, |root| store(root, &place.path, value));
        match stored {
            Some(result) => Ok(result?),
            None => Err(RuntimeError::UndefinedVariable(place.root.to_string()).into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn ints(values: &[i64]) -> Value {
        Value::array_from_vec(values.iter().map(|v| Value::Int(*v)).collect())
    }

    fn point(x: i64) -> Value {
        Value::Struct {
            name: "P".into(),
            fields: HashMap::from([("x".to_string(), Value::Int(x))]),
        }
    }

    #[test]
    fn store_replaces_the_root_for_an_empty_path() {
        let mut root = Value::Int(1);
        store(&mut root, &[], Value::Int(2)).unwrap();
        assert_eq!(root, Value::Int(2));
    }

    #[test]
    fn store_reaches_an_element_of_a_nested_array() {
        let mut root = Value::array_from_vec(vec![ints(&[0, 0]), ints(&[0, 0])]);
        let path = [PlaceStep::Index(1), PlaceStep::Index(0)];
        store(&mut root, &path, Value::Int(5)).unwrap();
        assert_eq!(
            root,
            Value::array_from_vec(vec![ints(&[0, 0]), ints(&[5, 0])])
        );
    }

    #[test]
    fn store_leaves_another_holder_of_a_shared_array_unchanged() {
        let mut root = ints(&[1, 2]);
        let other = root.clone();
        store(&mut root, &[PlaceStep::Index(0)], Value::Int(9)).unwrap();
        assert_eq!(root, ints(&[9, 2]));
        assert_eq!(other, ints(&[1, 2]));
    }

    #[test]
    fn store_reaches_a_field_of_an_array_element() {
        let mut root = Value::array_from_vec(vec![point(1), point(2)]);
        let path = [PlaceStep::Index(1), PlaceStep::Field("x")];
        store(&mut root, &path, Value::Int(7)).unwrap();
        assert_eq!(part(&root, &path).unwrap(), &Value::Int(7));
        assert_eq!(
            part(&root, &[PlaceStep::Index(0), PlaceStep::Field("x")]).unwrap(),
            &Value::Int(1)
        );
    }

    #[test]
    fn store_adds_a_field_named_by_the_last_step() {
        let mut root = point(1);
        store(&mut root, &[PlaceStep::Field("y")], Value::Int(2)).unwrap();
        assert_eq!(
            part(&root, &[PlaceStep::Field("y")]).unwrap(),
            &Value::Int(2)
        );
    }

    #[test]
    fn store_rejects_a_missing_field_on_the_way() {
        let mut root = point(1);
        let path = [PlaceStep::Field("inner"), PlaceStep::Field("v")];
        let error = store(&mut root, &path, Value::Int(2)).unwrap_err();
        assert!(matches!(error, RuntimeError::TypeError(_)), "{error:?}");
        assert_eq!(root, point(1));
    }

    #[test]
    fn store_rejects_an_index_outside_the_array() {
        let mut root = ints(&[1, 2]);
        for index in [2, -1] {
            let error = store(&mut root, &[PlaceStep::Index(index)], Value::Int(9)).unwrap_err();
            assert!(
                matches!(error, RuntimeError::IndexOutOfBounds { length: 2, .. }),
                "{error:?}"
            );
        }
        assert_eq!(root, ints(&[1, 2]));
    }

    #[test]
    fn store_rejects_a_step_that_does_not_fit_the_value() {
        let mut root = Value::Int(1);
        let error = store(&mut root, &[PlaceStep::Index(0)], Value::Int(9)).unwrap_err();
        assert!(
            matches!(error, RuntimeError::InvalidAssignTarget),
            "{error:?}"
        );
        let error = part(&root, &[PlaceStep::Field("x")]).unwrap_err();
        assert!(
            matches!(error, RuntimeError::InvalidAssignTarget),
            "{error:?}"
        );
    }
}
