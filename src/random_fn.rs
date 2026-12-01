//! `fn:random-number-generator`: a deterministic SplitMix64 stream. `next` and `permute` are
//! internal named functions with the generator state fixed, so no native closures are needed.
use crate::{
    Diagnostic,
    number::Number,
    xpath::{FunctionValue, Item, MapValue, Value},
};
use std::rc::Rc;

pub(crate) const NEXT: &str = "\0random-next";
pub(crate) const PERMUTE: &str = "\0random-permute";

fn splitmix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn state_item<'a>(state: u64) -> Value<'a> {
    // The state travels as an exact integer so it survives being stored in a function item.
    vec![Item::Number(Number::Integer(state.into()))]
}

fn decode(state: &Value<'_>) -> Result<u64, Diagnostic> {
    match state.as_slice() {
        [Item::Number(Number::Integer(n))] => u64::try_from(n.clone())
            .map_err(|_| Diagnostic::new("XPTY0004", "invalid generator state", "run")),
        _ => Err(Diagnostic::new(
            "XPTY0004",
            "invalid generator state",
            "run",
        )),
    }
}

fn bound<'a>(name: &str, arity: usize, state: u64) -> Item<'a> {
    Item::Function(Rc::new(FunctionValue::Partial(
        Rc::new(FunctionValue::Named(name.into(), arity, None)),
        std::iter::once(Some(state_item(state)))
            .chain(std::iter::repeat_n(None, arity - 1))
            .collect(),
    )))
}

/// The generator map for a state: the first number plus the `next` and `permute` functions.
fn generator<'a>(mut state: u64) -> Value<'a> {
    let value = splitmix(&mut state);
    let number = (value >> 11) as f64 / (1u64 << 53) as f64;
    let next_state = state;
    let mut permute_state = state;
    splitmix(&mut permute_state);
    let mut map = MapValue::default();
    map.insert(
        Item::String("number".into()),
        vec![Item::Number(Number::Double(number))],
    );
    map.insert(
        Item::String("next".into()),
        vec![bound(NEXT, 1, next_state)],
    );
    map.insert(
        Item::String("permute".into()),
        vec![bound(PERMUTE, 2, permute_state)],
    );
    vec![Item::Map(Rc::new(map))]
}

/// `fn:random-number-generator($seed)`; without a seed the stream starts from the clock.
pub(crate) fn random_number_generator<'a>(
    seed: Option<&Value<'a>>,
) -> Result<Value<'a>, Diagnostic> {
    use std::hash::{Hash, Hasher};
    let start = match seed.map(Vec::as_slice) {
        None | Some([]) => std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0x1234_5678, |d| d.as_nanos() as u64),
        Some([item]) => {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            crate::xpath::atomize(item).string().hash(&mut hasher);
            hasher.finish()
        }
        Some(_) => {
            return Err(Diagnostic::new(
                "XPTY0004",
                "the seed must be a single atomic value",
                "run",
            ));
        }
    };
    Ok(generator(start))
}

/// The internal `next` function: the generator that follows `state`.
pub(crate) fn next<'a>(state: &Value<'a>) -> Result<Value<'a>, Diagnostic> {
    Ok(generator(decode(state)?))
}

/// The internal `permute` function: a random permutation of `items` from `state`.
pub(crate) fn permute<'a>(state: &Value<'a>, items: &Value<'a>) -> Result<Value<'a>, Diagnostic> {
    let mut state = decode(state)?;
    let mut shuffled = items.clone();
    for index in (1..shuffled.len()).rev() {
        let pick = (splitmix(&mut state) % (index as u64 + 1)) as usize;
        shuffled.swap(index, pick);
    }
    Ok(shuffled)
}
