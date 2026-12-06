//! Expression evaluation (DESIGN.md §6.4) against the game state.

use data::{GameState, Value};

use crate::ast::{BinOp, Expr, UnOp};

/// The object a script was started from (`room.<field>` refers to it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectRef {
    pub room: String,
    pub object: String,
}

/// What an expression can see.
pub struct Scope<'a> {
    pub state: &'a GameState,
    pub object: Option<&'a ObjectRef>,
}

/// Evaluates `expr`. Errors are plain messages; the caller adds the location.
pub fn eval(expr: &Expr, scope: &Scope) -> Result<Value, String> {
    match expr {
        Expr::Lit(v) => Ok(v.clone()),
        Expr::Path(path, _) => read_path(path, scope),
        Expr::Call(path, args, _) => {
            let args = args
                .iter()
                .map(|a| eval(a, scope))
                .collect::<Result<Vec<_>, _>>()?;
            call(path, &args, scope)
        }
        Expr::Unary(UnOp::Not, e) => Ok(Value::Bool(!eval(e, scope)?.truthy())),
        Expr::Unary(UnOp::Neg, e) => match eval(e, scope)? {
            Value::Int(i) => Ok(Value::Int(-i)),
            Value::Float(f) => Ok(Value::Float(-f)),
            Value::Nil => Ok(Value::Int(0)),
            v => Err(format!(
                "'-' sayı ister, {} bulundu / '-' needs a number",
                v.type_name()
            )),
        },
        // `and` / `or` only evaluate the right side when needed.
        Expr::Binary(BinOp::And, l, r) => Ok(Value::Bool(
            eval(l, scope)?.truthy() && eval(r, scope)?.truthy(),
        )),
        Expr::Binary(BinOp::Or, l, r) => Ok(Value::Bool(
            eval(l, scope)?.truthy() || eval(r, scope)?.truthy(),
        )),
        Expr::Binary(op, l, r) => binary(op, eval(l, scope)?, eval(r, scope)?),
    }
}

fn read_path(path: &[String], scope: &Scope) -> Result<Value, String> {
    let state = scope.state;
    let parts: Vec<&str> = path.iter().map(String::as_str).collect();
    Ok(match parts.as_slice() {
        ["flags", name] => state.flags.get(*name).cloned().unwrap_or_default(),
        ["room", field] => {
            let Some(obj) = scope.object else {
                return Err(
                    "room.* yalnızca bir objeden başlatılan scriptlerde kullanılabilir / \
                     room.* only works in scripts started from an object"
                        .into(),
                );
            };
            state.room_value(&obj.room, &obj.object, field)
        }
        ["money"] => Value::Int(state.wallet as i64),
        ["lang"] => Value::Str(state.lang.clone()),
        ["party", "leader"] => state.leader().map_or(Value::Nil, |l| Value::Str(l.into())),
        ["party", "size"] => Value::Int(state.party.len() as i64),
        ["party", who, field] => {
            let member = state.members.get(*who).cloned().unwrap_or_default();
            match *field {
                "emotion" => Value::Str(member.emotion),
                "outfit" => Value::Str(member.outfit),
                "in_party" => Value::Bool(state.party.iter().any(|m| m == who)),
                "hp" => Value::Int(member.hp.into()),
                "max_hp" => Value::Int(member.max_hp.into()),
                "mp" => Value::Int(member.mp.into()),
                "max_mp" => Value::Int(member.max_mp.into()),
                "level" => Value::Int(member.level.into()),
                "exp" => Value::Int(member.exp.min(i64::MAX as u64) as i64),
                "down" => Value::Bool(member.is_down()),
                _ => {
                    return Err(format!(
                        "bilinmeyen alan party.{who}.{field} / unknown field"
                    ))
                }
            }
        }
        _ => {
            return Err(format!(
                "bilinmeyen değişken '{}' / unknown variable",
                path.join(".")
            ))
        }
    })
}

fn call(path: &[String], args: &[Value], scope: &Scope) -> Result<Value, String> {
    let name = path.join(".");
    let one_string = || match args {
        [Value::Str(s)] => Ok(s.as_str()),
        _ => Err(format!(
            "{name}(...) tek bir metin ister, örn. {name}(\"anahtar\") / takes one string"
        )),
    };
    match name.as_str() {
        "has_item" => Ok(Value::Bool(scope.state.item_count(one_string()?) > 0)),
        "item.count" => Ok(Value::Int(scope.state.item_count(one_string()?) as i64)),
        _ => Err(format!("bilinmeyen fonksiyon '{name}' / unknown function")),
    }
}

/// Numbers for arithmetic: `Nil` counts as 0.
enum Num {
    I(i64),
    F(f64),
}

fn num(v: &Value) -> Option<Num> {
    match v {
        Value::Int(i) => Some(Num::I(*i)),
        Value::Float(f) => Some(Num::F(*f)),
        Value::Nil => Some(Num::I(0)),
        _ => None,
    }
}

fn as_f64(n: &Num) -> f64 {
    match n {
        Num::I(i) => *i as f64,
        Num::F(f) => *f,
    }
}

/// Equality where `Nil` (an unset variable) equals `false`, `0` and `""`.
pub fn values_equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Nil, other) | (other, Value::Nil) => !other.truthy(),
        (Value::Int(_) | Value::Float(_), Value::Int(_) | Value::Float(_)) => {
            as_f64(&num(a).unwrap_or(Num::I(0))) == as_f64(&num(b).unwrap_or(Num::I(0)))
        }
        _ => a == b,
    }
}

fn binary(op: &BinOp, a: Value, b: Value) -> Result<Value, String> {
    use std::cmp::Ordering;
    let symbol = match op {
        BinOp::Eq => return Ok(Value::Bool(values_equal(&a, &b))),
        BinOp::NotEq => return Ok(Value::Bool(!values_equal(&a, &b))),
        BinOp::Lt => "<",
        BinOp::Le => "<=",
        BinOp::Gt => ">",
        BinOp::Ge => ">=",
        BinOp::Add => "+",
        BinOp::Sub => "-",
        BinOp::Mul => "*",
        BinOp::Div => "/",
        BinOp::And | BinOp::Or => unreachable!("handled in eval"),
    };
    let type_err = || {
        format!(
            "'{symbol}' {} ve {} ile kullanılamaz / cannot apply '{symbol}' to {} and {}",
            a.type_name(),
            b.type_name(),
            a.type_name(),
            b.type_name()
        )
    };

    // Text: `+` joins, comparisons are alphabetical.
    if let (Value::Str(x), Value::Str(y)) = (&a, &b) {
        let ord = x.cmp(y);
        return match op {
            BinOp::Add => Ok(Value::Str(format!("{x}{y}"))),
            BinOp::Lt => Ok(Value::Bool(ord == Ordering::Less)),
            BinOp::Le => Ok(Value::Bool(ord != Ordering::Greater)),
            BinOp::Gt => Ok(Value::Bool(ord == Ordering::Greater)),
            BinOp::Ge => Ok(Value::Bool(ord != Ordering::Less)),
            _ => Err(type_err()),
        };
    }
    if matches!(op, BinOp::Add) && (matches!(a, Value::Str(_)) || matches!(b, Value::Str(_))) {
        return Ok(Value::Str(format!("{a}{b}")));
    }

    let (Some(x), Some(y)) = (num(&a), num(&b)) else {
        return Err(type_err());
    };
    if let (BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge, xf, yf) = (op, as_f64(&x), as_f64(&y)) {
        return Ok(Value::Bool(match op {
            BinOp::Lt => xf < yf,
            BinOp::Le => xf <= yf,
            BinOp::Gt => xf > yf,
            _ => xf >= yf,
        }));
    }
    match (x, y) {
        (Num::I(x), Num::I(y)) => match op {
            BinOp::Add => Ok(Value::Int(x.wrapping_add(y))),
            BinOp::Sub => Ok(Value::Int(x.wrapping_sub(y))),
            BinOp::Mul => Ok(Value::Int(x.wrapping_mul(y))),
            _ if y == 0 => Err("sıfıra bölme / division by zero".into()),
            // Whole result stays an int: 6 / 3 == 2, 7 / 2 == 3.5.
            _ if x % y == 0 => Ok(Value::Int(x / y)),
            _ => Ok(Value::Float(x as f64 / y as f64)),
        },
        (x, y) => {
            let (x, y) = (as_f64(&x), as_f64(&y));
            match op {
                BinOp::Add => Ok(Value::Float(x + y)),
                BinOp::Sub => Ok(Value::Float(x - y)),
                BinOp::Mul => Ok(Value::Float(x * y)),
                _ if y == 0.0 => Err("sıfıra bölme / division by zero".into()),
                _ => Ok(Value::Float(x / y)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_expr;

    fn state() -> GameState {
        let mut s = GameState {
            wallet: 120,
            lang: "tr-tr".into(),
            ..Default::default()
        };
        s.join("ada");
        s.join("bora");
        s.member_mut("ada").emotion = "sad".into();
        s.flags.insert("sayac".into(), Value::Int(3));
        s.flags.insert("isim".into(), Value::Str("Ada".into()));
        s.give_item("anahtar", 2);
        s.set_room_value("ev", "kanepe", "picked", Value::Bool(true));
        s
    }

    fn ev(src: &str) -> Result<Value, String> {
        let st = state();
        let obj = ObjectRef {
            room: "ev".into(),
            object: "kanepe".into(),
        };
        let scope = Scope {
            state: &st,
            object: Some(&obj),
        };
        eval(&parse_expr("t", src).unwrap(), &scope)
    }

    fn yes(src: &str) {
        assert_eq!(ev(src), Ok(Value::Bool(true)), "{src}");
    }

    #[test]
    fn variables() {
        yes("flags.sayac == 3");
        yes("flags.yok == false");
        yes("flags.yok == 0");
        yes("not flags.yok");
        yes("money >= 100");
        yes("lang == \"tr-tr\"");
        yes("party.leader == \"ada\"");
        yes("party.size == 2");
        yes("party.ada.emotion == \"sad\"");
        yes("party.bora.emotion == \"neutral\"");
        yes("party.ada.in_party and not party.cem.in_party");
        yes("room.picked");
        yes("has_item(\"anahtar\") and not has_item(\"elma\")");
        yes("item.count(\"anahtar\") == 2");
        yes("party.ada.hp == party.ada.max_hp and party.ada.hp > 0");
        yes("party.ada.level == 1 and party.ada.exp == 0 and party.ada.mp > 0");
        yes("not party.ada.down");
    }

    #[test]
    fn arithmetic_and_text() {
        assert_eq!(ev("1 + 2 * 3"), Ok(Value::Int(7)));
        assert_eq!(ev("(1 + 2) * 3"), Ok(Value::Int(9)));
        assert_eq!(ev("7 / 2"), Ok(Value::Float(3.5)));
        assert_eq!(ev("6 / 3"), Ok(Value::Int(2)));
        assert_eq!(ev("flags.yok + 1"), Ok(Value::Int(1)));
        assert_eq!(ev("-flags.sayac"), Ok(Value::Int(-3)));
        assert_eq!(
            ev("\"Merhaba \" + flags.isim"),
            Ok(Value::Str("Merhaba Ada".into()))
        );
        assert_eq!(ev("\"x\" + 1"), Ok(Value::Str("x1".into())));
        yes("1 == 1.0");
        yes("\"a\" < \"b\"");
    }

    #[test]
    fn short_circuit() {
        // The right side would be an error, but is never evaluated.
        yes("true or nope.nope");
        assert_eq!(ev("false and nope.nope"), Ok(Value::Bool(false)));
    }

    #[test]
    fn errors() {
        assert!(ev("1 / 0").unwrap_err().contains("sıfıra"));
        assert!(ev("\"a\" - 1").unwrap_err().contains("'-'"));
        assert!(ev("bilinmez").unwrap_err().contains("bilinmeyen değişken"));
        assert!(ev("party.ada.boy").unwrap_err().contains("bilinmeyen alan"));
        assert!(ev("has_item(3)").unwrap_err().contains("metin"));

        let st = state();
        let scope = Scope {
            state: &st,
            object: None,
        };
        let e = eval(&parse_expr("t", "room.picked").unwrap(), &scope).unwrap_err();
        assert!(e.contains("objeden"));
    }
}
