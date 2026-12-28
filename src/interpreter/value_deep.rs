//! Values nested thousands of levels deep.
//!
//! A list built from an enum (`Cons(1, Cons(2, ...))`), a chain of structs
//! linked through `Option`, a map inside a map inside a map: such a value is
//! as deep as the data is long. Copying, dropping, comparing and printing it
//! used to recurse once per level on the stack of the host, and a list of
//! 4,000 nodes ended `fj` with "has overflowed its stack" (HONEST_AUDIT_V37
//! robustness-security-8).
//!
//! Each of the four operations now recurses for the first [`MAX_RECURSION`]
//! levels only, which is the fast way and the one ordinary values take, and
//! goes on from there with a loop and a list on the heap.

use std::cell::Cell;
use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use super::value::Value;

/// How many levels the recursive forms go into a value before the loops in
/// this module take over. With 64, each of the four operations stays within
/// 256 kB of stack in a debug build (the tests below run on such a thread);
/// ordinary values are nowhere near as deep.
pub(crate) const MAX_RECURSION: u32 = 64;

thread_local! {
    /// How many levels of a value the current thread is inside of.
    static DEPTH: Cell<u32> = const { Cell::new(0) };
}

/// One level of recursion into a value. While it lives, operations on the
/// parts of that value count as one level deeper.
pub(crate) struct Level;

impl Level {
    /// Enters one more level. Returns `None` when [`MAX_RECURSION`] levels
    /// are open already (or the thread is shutting down): the caller then
    /// goes on without recursion.
    #[inline]
    pub(crate) fn enter() -> Option<Level> {
        DEPTH
            .try_with(|depth| {
                let open = depth.get();
                (open < MAX_RECURSION).then(|| {
                    depth.set(open + 1);
                    Level
                })
            })
            .ok()
            .flatten()
    }
}

impl Drop for Level {
    #[inline]
    fn drop(&mut self) {
        let _ = DEPTH.try_with(|depth| depth.set(depth.get().saturating_sub(1)));
    }
}

/// The values that a container holds directly, taken out of it.
enum Children {
    List(Vec<Value>),
    Named(HashMap<String, Value>),
    One(Value),
}

impl Children {
    /// Moves the children that hold values themselves onto `pending`; the
    /// others are dropped here.
    fn move_into(self, pending: &mut Vec<Value>) {
        match self {
            Children::List(items) => pending.extend(items.into_iter().filter(Value::is_container)),
            Children::Named(items) => {
                pending.extend(items.into_values().filter(Value::is_container));
            }
            Children::One(item) => {
                if item.is_container() {
                    pending.push(item);
                }
            }
        }
    }
}

impl Value {
    /// Whether this value holds other values directly.
    #[inline]
    pub(crate) fn is_container(&self) -> bool {
        matches!(
            self,
            Value::Array(_)
                | Value::Tuple(_)
                | Value::Struct { .. }
                | Value::Enum { data: Some(_), .. }
                | Value::Map(_)
                | Value::Generator { .. }
                | Value::TraitObject { .. }
        )
    }

    /// Takes the values out of a container, leaving it empty. `None` when
    /// there is nothing to take: no container, an empty one, or an array
    /// that another value shares.
    fn take_children(&mut self) -> Option<Children> {
        match self {
            Value::Array(items) => {
                // Shared: the last owner takes them. (No weak references to
                // these arrays exist, so one strong count means sole owner.)
                if Arc::strong_count(items) != 1 {
                    return None;
                }
                let items = Arc::get_mut(items)?;
                (!items.is_empty()).then(|| Children::List(std::mem::take(items)))
            }
            Value::Tuple(items) | Value::Generator { values: items, .. } => {
                (!items.is_empty()).then(|| Children::List(std::mem::take(items)))
            }
            Value::Struct { fields: items, .. } | Value::Map(items) => {
                (!items.is_empty()).then(|| Children::Named(std::mem::take(items)))
            }
            Value::Enum { data, .. } => {
                // The payload is shared between copies of the value: only
                // its last owner takes what is inside.
                let payload = data.as_mut()?;
                if Arc::strong_count(payload) != 1 {
                    return None;
                }
                let inner = Arc::get_mut(payload)?;
                inner
                    .is_container()
                    .then(|| Children::One(std::mem::replace(inner, Value::Null)))
            }
            Value::TraitObject { concrete, .. } => concrete
                .is_container()
                .then(|| Children::One(std::mem::replace(&mut **concrete, Value::Null))),
            _ => None,
        }
    }

    /// Drops what this container holds: by recursion while the value is
    /// shallow, by a loop from [`MAX_RECURSION`] levels on.
    fn drop_children(&mut self) {
        let Some(children) = self.take_children() else {
            return;
        };
        match Level::enter() {
            Some(_level) => drop(children),
            None => drop_iteratively(children),
        }
    }
}

// A type with a destructor cannot be taken apart by a pattern. These take the
// inside of a value instead, and leave `Null` or an empty container behind.
// `None` means the value is of another kind, and is untouched.
impl Value {
    /// The shared array of this value, which becomes `Null`.
    pub fn take_array(&mut self) -> Option<Arc<Vec<Value>>> {
        let Value::Array(items) = &*self else {
            return None;
        };
        let items = Arc::clone(items);
        // Released here: the count is then what it was, and the caller can
        // change the array without copying it.
        *self = Value::Null;
        Some(items)
    }

    /// The items of an array: taken when this value is their only owner,
    /// copied when the array is shared.
    pub fn take_array_items(&mut self) -> Option<Vec<Value>> {
        let Value::Array(items) = self else {
            return None;
        };
        Some(match Arc::get_mut(items) {
            Some(owned) => std::mem::take(owned),
            None => items.as_ref().clone(),
        })
    }

    /// The items of a tuple.
    pub fn take_tuple_items(&mut self) -> Option<Vec<Value>> {
        match self {
            Value::Tuple(items) => Some(std::mem::take(items)),
            _ => None,
        }
    }

    /// The entries of a map.
    pub fn take_map(&mut self) -> Option<HashMap<String, Value>> {
        match self {
            Value::Map(items) => Some(std::mem::take(items)),
            _ => None,
        }
    }

    /// The text of a string.
    pub fn take_string(&mut self) -> Option<String> {
        match self {
            Value::Str(text) => Some(std::mem::take(text)),
            _ => None,
        }
    }
}

impl Drop for Value {
    #[inline]
    fn drop(&mut self) {
        if self.is_container() {
            self.drop_children();
        }
    }
}

/// Drops `children` and everything below them without recursion.
fn drop_iteratively(children: Children) {
    let mut pending: Vec<Value> = Vec::new();
    children.move_into(&mut pending);
    while let Some(mut value) = pending.pop() {
        if let Some(children) = value.take_children() {
            children.move_into(&mut pending);
        }
        // `value` is dropped here, empty: its own `drop` finds nothing.
    }
}

impl Clone for Value {
    fn clone(&self) -> Self {
        match self {
            Value::Null => Value::Null,
            Value::Int(v) => Value::Int(*v),
            Value::Float(v) => Value::Float(*v),
            Value::Bool(v) => Value::Bool(*v),
            Value::Char(v) => Value::Char(*v),
            Value::Str(v) => Value::Str(v.clone()),
            // Shared, not copied: one count more.
            Value::Array(items) => Value::Array(Arc::clone(items)),
            Value::Tuple(items) => match Level::enter() {
                Some(_level) => Value::Tuple(items.clone()),
                None => clone_iteratively(self),
            },
            Value::Struct { name, fields } => match Level::enter() {
                Some(_level) => Value::Struct {
                    name: name.clone(),
                    fields: fields.clone(),
                },
                None => clone_iteratively(self),
            },
            // The payload is shared, not copied: one count more. A list
            // built from an enum is copied in one step, whatever its length.
            Value::Enum { variant, data } => Value::Enum {
                variant: variant.clone(),
                data: data.clone(),
            },
            Value::Function(v) => Value::Function(v.clone()),
            Value::BuiltinFn(v) => Value::BuiltinFn(v.clone()),
            Value::Map(items) => match Level::enter() {
                Some(_level) => Value::Map(items.clone()),
                None => clone_iteratively(self),
            },
            Value::Pointer(v) => Value::Pointer(*v),
            Value::Tensor(v) => Value::Tensor(v.clone()),
            Value::Quantized(v) => Value::Quantized(v.clone()),
            Value::Optimizer(v) => Value::Optimizer(v.clone()),
            Value::Layer(v) => Value::Layer(v.clone()),
            Value::Iterator(v) => Value::Iterator(Arc::clone(v)),
            Value::Future { task_id } => Value::Future { task_id: *task_id },
            Value::Generator {
                name,
                values,
                position,
            } => match Level::enter() {
                Some(_level) => Value::Generator {
                    name: name.clone(),
                    values: values.clone(),
                    position: *position,
                },
                None => clone_iteratively(self),
            },
            Value::TraitObject {
                trait_name,
                concrete,
                concrete_type,
                vtable,
            } => match Level::enter() {
                Some(_level) => Value::TraitObject {
                    trait_name: trait_name.clone(),
                    concrete: concrete.clone(),
                    concrete_type: concrete_type.clone(),
                    vtable: vtable.clone(),
                },
                None => clone_iteratively(self),
            },
            Value::Cap { inner } => Value::Cap {
                inner: Arc::clone(inner),
            },
        }
    }
}

/// A step of [`clone_iteratively`].
enum Step<'a> {
    /// Copy this value: either push the copy, or push the steps that copy
    /// its parts and then put them together.
    Copy(&'a Value),
    /// The last `n` copies are the items of a tuple.
    Tuple(usize),
    /// The last copies are the fields of this struct, in the order of the
    /// keys.
    Struct(&'a str, Vec<&'a String>),
    /// The last copies are the values of a map, in the order of the keys.
    Map(Vec<&'a String>),
    /// The last `n` copies are the values of this generator.
    Generator(&'a str, usize, usize),
    /// The last copy is the concrete value of this trait object.
    TraitObject(&'a Value),
}

/// Copies `root` and everything below it without recursion.
fn clone_iteratively(root: &Value) -> Value {
    let mut steps = vec![Step::Copy(root)];
    let mut copies: Vec<Value> = Vec::new();
    while let Some(step) = steps.pop() {
        match step {
            Step::Copy(value) => plan_copy(value, &mut steps, &mut copies),
            Step::Tuple(n) => {
                let items = copies.split_off(copies.len() - n);
                copies.push(Value::Tuple(items));
            }
            Step::Struct(name, keys) => {
                let values = copies.split_off(copies.len() - keys.len());
                copies.push(Value::Struct {
                    name: name.to_string(),
                    fields: keys.into_iter().cloned().zip(values).collect(),
                });
            }
            Step::Map(keys) => {
                let values = copies.split_off(copies.len() - keys.len());
                copies.push(Value::Map(keys.into_iter().cloned().zip(values).collect()));
            }
            Step::Generator(name, position, n) => {
                let values = copies.split_off(copies.len() - n);
                copies.push(Value::Generator {
                    name: name.to_string(),
                    values,
                    position,
                });
            }
            Step::TraitObject(original) => {
                let concrete = copies.pop().unwrap_or(Value::Null);
                copies.push(trait_object_like(original, concrete));
            }
        }
    }
    copies.pop().unwrap_or(Value::Null)
}

/// Either copies `value` onto `copies` (a value without parts), or plans
/// the copy of its parts, first to last, followed by the step that puts
/// them together.
fn plan_copy<'a>(value: &'a Value, steps: &mut Vec<Step<'a>>, copies: &mut Vec<Value>) {
    fn parts<'a>(steps: &mut Vec<Step<'a>>, items: impl DoubleEndedIterator<Item = &'a Value>) {
        steps.extend(items.rev().map(Step::Copy));
    }
    match value {
        Value::Tuple(items) => {
            steps.push(Step::Tuple(items.len()));
            parts(steps, items.iter());
        }
        Value::Struct { name, fields } => {
            let (keys, values): (Vec<&String>, Vec<&Value>) = fields.iter().unzip();
            steps.push(Step::Struct(name, keys));
            parts(steps, values.into_iter());
        }
        Value::Map(items) => {
            let (keys, values): (Vec<&String>, Vec<&Value>) = items.iter().unzip();
            steps.push(Step::Map(keys));
            parts(steps, values.into_iter());
        }
        Value::Generator {
            name,
            values,
            position,
        } => {
            steps.push(Step::Generator(name, *position, values.len()));
            parts(steps, values.iter());
        }
        Value::TraitObject { concrete, .. } => {
            steps.push(Step::TraitObject(value));
            steps.push(Step::Copy(concrete));
        }
        // No parts to go into: an array and the payload of an enum are
        // shared, the rest hold no values.
        other => copies.push(other.clone()),
    }
}

/// A trait object like `original` around `concrete`.
fn trait_object_like(original: &Value, concrete: Value) -> Value {
    match original {
        Value::TraitObject {
            trait_name,
            concrete_type,
            vtable,
            ..
        } => Value::TraitObject {
            trait_name: trait_name.clone(),
            concrete: Box::new(concrete),
            concrete_type: concrete_type.clone(),
            vtable: vtable.clone(),
        },
        _ => concrete,
    }
}

/// Compares two containers: `recursive` while they are shallow, a loop from
/// [`MAX_RECURSION`] levels on.
#[inline]
pub(crate) fn nested_eq(a: &Value, b: &Value, recursive: impl FnOnce() -> bool) -> bool {
    match Level::enter() {
        Some(_level) => recursive(),
        None => eq_iteratively(a, b),
    }
}

/// Whether `a` and `b` are equal, without recursion. Agrees with
/// `PartialEq for Value`.
fn eq_iteratively(a: &Value, b: &Value) -> bool {
    /// Adds the pairs of two maps with the same keys; `false` otherwise.
    fn named<'a>(
        pairs: &mut Vec<(&'a Value, &'a Value)>,
        a: &'a HashMap<String, Value>,
        b: &'a HashMap<String, Value>,
    ) -> bool {
        if a.len() != b.len() {
            return false;
        }
        for (key, left) in a {
            match b.get(key) {
                Some(right) => pairs.push((left, right)),
                None => return false,
            }
        }
        true
    }

    let mut pairs = vec![(a, b)];
    while let Some(pair) = pairs.pop() {
        let same = match pair {
            (Value::Array(a), Value::Array(b)) => {
                pairs.extend(a.iter().zip(b.iter()));
                a.len() == b.len()
            }
            (Value::Tuple(a), Value::Tuple(b)) => {
                pairs.extend(a.iter().zip(b.iter()));
                a.len() == b.len()
            }
            (
                Value::Struct {
                    name: n1,
                    fields: f1,
                },
                Value::Struct {
                    name: n2,
                    fields: f2,
                },
            ) => n1 == n2 && named(&mut pairs, f1, f2),
            (Value::Map(a), Value::Map(b)) => named(&mut pairs, a, b),
            (
                Value::Enum {
                    variant: v1,
                    data: d1,
                },
                Value::Enum {
                    variant: v2,
                    data: d2,
                },
            ) => {
                v1 == v2
                    && match (d1, d2) {
                        (Some(left), Some(right)) => {
                            pairs.push((left.as_ref(), right.as_ref()));
                            true
                        }
                        (None, None) => true,
                        _ => false,
                    }
            }
            (
                Value::TraitObject {
                    concrete: c1,
                    trait_name: t1,
                    ..
                },
                Value::TraitObject {
                    concrete: c2,
                    trait_name: t2,
                    ..
                },
            ) => {
                pairs.push((c1, c2));
                t1 == t2
            }
            // Values without parts, or of different kinds: `==` does not
            // recurse for these.
            (left, right) => left == right,
        };
        if !same {
            return false;
        }
    }
    true
}

/// A piece of the text of a value, for [`fmt_iteratively`].
enum Piece<'a> {
    Value(&'a Value),
    Text(&'a str),
}

/// Writes `root` as `Display for Value` does, without recursion.
pub(crate) fn fmt_iteratively(root: &Value, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    /// Plans `open`, the items separated by ", ", then `close`.
    fn list<'a>(
        pieces: &mut Vec<Piece<'a>>,
        open: &'a str,
        items: impl DoubleEndedIterator<Item = &'a Value> + ExactSizeIterator,
        close: &'a str,
    ) {
        pieces.push(Piece::Text(close));
        for (at, item) in items.enumerate().rev() {
            pieces.push(Piece::Value(item));
            if at > 0 {
                pieces.push(Piece::Text(", "));
            }
        }
        pieces.push(Piece::Text(open));
    }

    /// Plans `open`, then `before key between value` for every entry,
    /// separated by ", ", then `close`.
    fn named<'a>(
        pieces: &mut Vec<Piece<'a>>,
        open: &'a str,
        entries: &'a HashMap<String, Value>,
        (before, between): (&'a str, &'a str),
        close: &'a str,
    ) {
        pieces.push(Piece::Text(close));
        let entries: Vec<(&String, &Value)> = entries.iter().collect();
        for (at, (key, value)) in entries.into_iter().enumerate().rev() {
            pieces.push(Piece::Value(value));
            pieces.push(Piece::Text(between));
            pieces.push(Piece::Text(key));
            pieces.push(Piece::Text(before));
            if at > 0 {
                pieces.push(Piece::Text(", "));
            }
        }
        pieces.push(Piece::Text(open));
    }

    let mut pieces = vec![Piece::Value(root)];
    while let Some(piece) = pieces.pop() {
        match piece {
            Piece::Text(text) => f.write_str(text)?,
            Piece::Value(Value::Array(items)) => list(&mut pieces, "[", items.iter(), "]"),
            Piece::Value(Value::Tuple(items)) => list(&mut pieces, "(", items.iter(), ")"),
            Piece::Value(Value::Struct { name, fields }) => {
                named(&mut pieces, " { ", fields, ("", ": "), " }");
                pieces.push(Piece::Text(name));
            }
            Piece::Value(Value::Map(items)) => named(&mut pieces, "{", items, ("\"", "\": "), "}"),
            Piece::Value(Value::Enum {
                variant,
                data: Some(payload),
            }) => {
                pieces.push(Piece::Text(")"));
                pieces.push(Piece::Value(payload));
                pieces.push(Piece::Text("("));
                pieces.push(Piece::Text(variant));
            }
            // No parts to go into: `Display` does not recurse for these.
            Piece::Value(other) => other.fmt_without_parts(f)?,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `work` on a thread with a 256 kB stack: a recursion per level
    /// of a deep value overflows it at once, and the message names the
    /// thread.
    fn on_a_small_stack<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
        std::thread::Builder::new()
            .name("deep-value-on-256kB".into())
            .stack_size(256 * 1024)
            .spawn(work)
            .expect("spawn")
            .join()
            .expect("the work must not panic")
    }

    fn nil() -> Value {
        Value::Enum {
            variant: "Nil".into(),
            data: None,
        }
    }

    /// `Cons((n-1, Cons((n-2, ... Nil))))`, built without recursion.
    fn list(n: i64) -> Value {
        let mut list = nil();
        for i in 0..n {
            list = Value::Enum {
                variant: "Cons".into(),
                data: Some(std::sync::Arc::new(Value::Tuple(vec![Value::Int(i), list]))),
            };
        }
        list
    }

    /// `levels` wrappers of one kind around the integer 7.
    fn nested(levels: usize, wrap: impl Fn(Value) -> Value) -> Value {
        let mut value = Value::Int(7);
        for _ in 0..levels {
            value = wrap(value);
        }
        value
    }

    fn in_array(inner: Value) -> Value {
        Value::array_from_vec(vec![inner])
    }
    fn in_tuple(inner: Value) -> Value {
        Value::Tuple(vec![Value::Int(1), inner])
    }
    fn in_map(inner: Value) -> Value {
        Value::Map(HashMap::from([("inner".to_string(), inner)]))
    }
    fn in_struct(inner: Value) -> Value {
        Value::Struct {
            name: "W".into(),
            fields: HashMap::from([("inner".to_string(), inner)]),
        }
    }

    const DEEP: usize = 200_000;

    #[test]
    fn a_deep_list_is_dropped_without_recursion() {
        on_a_small_stack(|| drop(list(DEEP as i64)));
    }

    #[test]
    fn a_deep_list_is_copied_and_compared_without_recursion() {
        on_a_small_stack(|| {
            let original = list(DEEP as i64);
            let copy = original.clone();
            assert!(copy == original);
            // One node less, and a difference at the far end only.
            assert!(copy != list(DEEP as i64 - 1));
            let mut other = nil();
            for i in 0..DEEP as i64 {
                let head = if i == 0 { -1 } else { i };
                other = Value::Enum {
                    variant: "Cons".into(),
                    data: Some(std::sync::Arc::new(Value::Tuple(vec![
                        Value::Int(head),
                        other,
                    ]))),
                };
            }
            assert!(copy != other);
        });
    }

    #[test]
    fn a_deep_list_is_printed_without_recursion() {
        let text = on_a_small_stack(|| list(5_000).to_string());
        assert!(
            text.starts_with("Cons((4999, Cons((4998, "),
            "{}",
            &text[..40]
        );
        assert!(text.ends_with(&format!("Cons((0, Nil{}", ")".repeat(10_000))));
        // `Cons((`, the number, `, ` per node; `Nil`; two `)` per node.
        let digits: usize = (0..5_000).map(|i: i64| i.to_string().len()).sum();
        assert_eq!(text.len(), 5_000 * 8 + digits + 3 + 5_000 * 2);
    }

    #[test]
    fn every_kind_of_container_nests_deeply() {
        for (kind, wrap) in [
            ("array", in_array as fn(Value) -> Value),
            ("tuple", in_tuple),
            ("map", in_map),
            ("struct", in_struct),
        ] {
            let ok = on_a_small_stack(move || {
                let original = nested(DEEP, wrap);
                let copy = original.clone();
                let equal = copy == original;
                let different = copy != nested(DEEP - 1, wrap);
                let printed = nested(2_000, wrap).to_string().len() > 2_000;
                equal && different && printed
            });
            assert!(ok, "{kind}");
        }
    }

    #[test]
    fn dropping_one_owner_of_a_shared_array_leaves_the_items_to_the_other() {
        let first = Value::array_from_vec(vec![in_tuple(Value::Str("kept".into()))]);
        let second = first.clone();
        drop(first);
        assert_eq!(second.to_string(), "[(1, kept)]");
        // The last owner releases them (nothing to observe but no leak
        // checker complaint and no crash).
        drop(second);
    }

    #[test]
    fn the_loops_give_what_the_recursion_gives() {
        // The same values through both paths: with no level left the loops
        // run from the top.
        let samples = vec![
            Value::Null,
            Value::Int(-3),
            Value::Float(2.5),
            Value::Bool(true),
            Value::Char('x'),
            Value::Str("text".into()),
            Value::array_from_vec(vec![]),
            Value::array_from_vec(vec![Value::Int(1), Value::Str("a".into())]),
            Value::Tuple(vec![]),
            Value::Tuple(vec![Value::Int(1), in_array(Value::Float(0.5))]),
            in_map(in_struct(Value::Tuple(vec![Value::Bool(false)]))),
            list(3),
            Value::Enum {
                variant: "Some".into(),
                data: Some(std::sync::Arc::new(Value::Int(5))),
            },
            nil(),
            Value::Pointer(0x1000),
            Value::BuiltinFn("len".into()),
        ];
        for value in &samples {
            let recursive_text = value.to_string();
            let recursive_copy = value.clone();
            // Hold every level, so that the operations below must loop.
            let held: Vec<Level> = std::iter::from_fn(Level::enter).collect();
            assert_eq!(held.len() as u32, MAX_RECURSION);
            let looped_text = value.to_string();
            let looped_copy = value.clone();
            let looped_equal = *value == looped_copy;
            drop(held);
            assert_eq!(looped_text, recursive_text);
            assert!(looped_equal, "{recursive_text}");
            assert!(looped_copy == recursive_copy, "{recursive_text}");
        }
    }

    #[test]
    fn the_formats_of_shallow_values_are_what_they_were() {
        assert_eq!(list(3).to_string(), "Cons((2, Cons((1, Cons((0, Nil))))))");
        assert_eq!(
            Value::Tuple(vec![
                Value::Int(1),
                Value::Str("a".into()),
                Value::Float(2.5)
            ])
            .to_string(),
            "(1, a, 2.5)"
        );
        assert_eq!(
            Value::array_from_vec(vec![Value::Int(1), Value::Int(2)]).to_string(),
            "[1, 2]"
        );
        assert_eq!(in_struct(Value::Int(3)).to_string(), "W { inner: 3 }");
        assert_eq!(in_map(Value::Int(3)).to_string(), "{\"inner\": 3}");
        assert_eq!(
            Value::Enum {
                variant: "Ok".into(),
                data: Some(std::sync::Arc::new(Value::Enum {
                    variant: "Some".into(),
                    data: Some(std::sync::Arc::new(in_array(Value::Int(1)))),
                })),
            }
            .to_string(),
            "Ok(Some([1]))"
        );
    }

    #[test]
    fn the_depth_is_restored_after_each_operation() {
        let before = DEPTH.with(Cell::get);
        let value = nested(500, in_tuple);
        let copy = value.clone();
        assert!(copy == value);
        let _ = value.to_string();
        drop(copy);
        drop(value);
        assert_eq!(DEPTH.with(Cell::get), before);
    }
}
