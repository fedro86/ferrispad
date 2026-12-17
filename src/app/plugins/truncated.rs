//! Whole numbers read from plugins, truncated toward zero (T0218).
//!
//! Up to mlua 0.12.1, a Lua number with a fraction, given where FerrisPad
//! takes an integer, was truncated toward zero: `get_line(n / 2)` with
//! `n = 5` read line 2, and a diagnostic at `line = 2.5` was shown on line 2.
//! mlua 0.12.2 made that conversion an error on Lua 5.4. Plugins keep the
//! rule they were written against: every integer FerrisPad reads from a
//! plugin (an API argument, a field of a hook result, an array index) is read
//! as [`Truncated`], which converts exactly as mlua 0.10 did.

use mlua::{FromLua, Lua, Value};

/// An integer from a plugin, read as mlua 0.10 read it.
///
/// - An integer is taken as it is.
/// - A number with a fraction is truncated toward zero (`2.9` is 2, `-0.5`
///   is 0).
/// - A string is coerced as Lua does (`"7"` is 7, `"2.5"` is 2).
/// - Anything else, a value out of `T`'s range, NaN or an infinity is an
///   error, as before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Truncated<T>(pub T);

impl<T: TryFrom<i64>> FromLua for Truncated<T> {
    fn from_lua(value: Value, lua: &Lua) -> mlua::Result<Self> {
        let from = value.type_name();
        let whole = match value {
            Value::Integer(i) => Some(i),
            Value::Number(n) => truncate(n),
            other => match lua.coerce_integer(other.clone())? {
                Some(i) => Some(i),
                None => match lua.coerce_number(other)? {
                    Some(n) => truncate(n),
                    None => {
                        return Err(conversion_error::<T>(
                            from,
                            "expected number or string coercible to number",
                        ));
                    }
                },
            },
        };
        whole
            .and_then(|i| T::try_from(i).ok())
            .map(Truncated)
            .ok_or_else(|| conversion_error::<T>(from, "out of range"))
    }
}

/// `n` without its fraction, when that fits an `i64`.
fn truncate(n: f64) -> Option<i64> {
    let whole = n.trunc();
    // -2^63 is exact in f64; 2^63 is the first value past i64::MAX. NaN fails
    // both comparisons.
    (whole >= i64::MIN as f64 && whole < -(i64::MIN as f64)).then_some(whole as i64)
}

fn conversion_error<T>(from: &'static str, message: &str) -> mlua::Error {
    mlua::Error::FromLuaConversionError {
        from,
        to: std::any::type_name::<T>().to_string(),
        message: Some(message.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read<T: TryFrom<i64>>(lua: &Lua, expr: &str) -> mlua::Result<T> {
        let value: Value = lua.load(format!("return {expr}")).eval()?;
        Truncated::<T>::from_lua(value, lua).map(|t| t.0)
    }

    #[test]
    fn a_fraction_is_truncated_toward_zero() {
        let lua = Lua::new();
        assert_eq!(read::<i32>(&lua, "5 / 2").unwrap(), 2);
        assert_eq!(read::<i32>(&lua, "2.9").unwrap(), 2);
        assert_eq!(read::<i32>(&lua, "-2.9").unwrap(), -2);
        assert_eq!(read::<u32>(&lua, "-0.5").unwrap(), 0);
        assert_eq!(read::<u8>(&lua, "127.5").unwrap(), 127);
        assert_eq!(read::<u32>(&lua, "4294967295.9").unwrap(), u32::MAX);
    }

    #[test]
    fn integers_and_whole_floats_are_taken_as_they_are() {
        let lua = Lua::new();
        assert_eq!(read::<i32>(&lua, "42").unwrap(), 42);
        assert_eq!(read::<i32>(&lua, "4 / 2").unwrap(), 2);
        assert_eq!(read::<u32>(&lua, "0").unwrap(), 0);
    }

    #[test]
    fn strings_are_coerced_then_truncated() {
        let lua = Lua::new();
        assert_eq!(read::<i32>(&lua, "'7'").unwrap(), 7);
        assert_eq!(read::<i32>(&lua, "'2.5'").unwrap(), 2);
        assert_eq!(read::<i32>(&lua, "'0x10'").unwrap(), 16);
    }

    #[test]
    fn what_mlua_0_10_refused_is_still_refused() {
        let lua = Lua::new();
        for expr in [
            "-1",
            "-1.0",
            "4294967296",
            "4294967296.5",
            "0/0",
            "math.huge",
            "-math.huge",
            "'abc'",
            "true",
            "nil",
            "{}",
        ] {
            assert!(read::<u32>(&lua, expr).is_err(), "{expr} must be refused");
        }
        assert!(read::<u8>(&lua, "256").is_err());
        assert!(read::<i32>(&lua, "2^31").is_err());
    }

    #[test]
    fn the_error_names_the_rust_type() {
        let lua = Lua::new();
        let err = read::<u32>(&lua, "-3").unwrap_err().to_string();
        assert_eq!(err, "error converting Lua integer to u32 (out of range)");
        let err = read::<u32>(&lua, "'abc'").unwrap_err().to_string();
        assert_eq!(
            err,
            "error converting Lua string to u32 (expected number or string coercible to number)"
        );
    }
}
