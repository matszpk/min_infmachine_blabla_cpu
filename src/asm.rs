use std::collections::HashMap;
use std::env;
use std::fmt::Debug;
use std::fs;

use nom::{
    IResult, branch::*, bytes::complete as bc, character::complete as cc, combinator::*, error::*,
    multi::*, sequence::*,
};

#[derive(Debug, Clone, PartialEq, Eq)]
enum ExprItem {
    IntegerLit(u128),
    Variable(String),
    Parenth(Box<ExprParenth>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpUnary {
    OpPlus,
    OpMinus,
    OpBoolNot,
    OpBitNot,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ExprUnaryArg {
    Item(ExprItem),
    Unary(Box<ExprUnary>),
    Parenth(Box<ExprParenth>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ExprUnary {
    op: OpUnary,
    arg: ExprUnaryArg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpMulDiv {
    OpMul,
    OpDiv,
    OpMod,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ExprMulDivArg {
    Item(ExprItem),
    Unary(ExprUnary),
    Parenth(Box<ExprParenth>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ExprMulDiv {
    op: OpMulDiv,
    arg1: ExprMulDivArg,
    arg2: ExprMulDivArg,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ExprAddSubArg {
    Item(ExprItem),
    Unary(ExprUnary),
    MulDiv(ExprMulDiv),
    Parenth(Box<ExprParenth>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ExprAddSub {
    sub: bool,
    arg1: ExprAddSubArg,
    arg2: ExprAddSubArg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpShift {
    OpShl,
    OpShr,
    OpSar,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ExprShiftArg {
    Item(ExprItem),
    Unary(ExprUnary),
    MulDiv(ExprMulDiv),
    AddSub(ExprAddSub),
    Parenth(Box<ExprParenth>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ExprShift {
    op: OpShift,
    arg1: ExprShiftArg,
    arg2: ExprShiftArg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpBitOp {
    OpAnd,
    OpOr,
    OpXor,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ExprBitOpArg {
    Item(ExprItem),
    Unary(ExprUnary),
    MulDiv(ExprMulDiv),
    AddSub(ExprAddSub),
    Shift(ExprShift),
    Parenth(Box<ExprParenth>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ExprBitOp {
    op: OpBitOp,
    arg1: ExprBitOpArg,
    arg2: ExprBitOpArg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpCmp {
    OpEq,
    OpNe,
    OpLt,
    OpLe,
    OpGt,
    OpGe,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ExprCmpArg {
    Item(ExprItem),
    Unary(ExprUnary),
    MulDiv(ExprMulDiv),
    AddSub(ExprAddSub),
    Shift(ExprShift),
    BitOp(ExprBitOp),
    Parenth(Box<ExprParenth>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ExprCmp {
    op: OpCmp,
    arg1: ExprCmpArg,
    arg2: ExprCmpArg,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ExprParenth {
    Item(ExprItem),
    Unary(ExprUnary),
    MulDiv(ExprMulDiv),
    AddSub(ExprAddSub),
    Shift(ExprShift),
    BitOp(ExprBitOp),
    Cmp(ExprCmp),
    Parenth(Box<ExprParenth>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Expr {
    Item(ExprItem),
    Unary(ExprUnary),
    MulDiv(ExprMulDiv),
    AddSub(ExprAddSub),
    Shift(ExprShift),
    BitOp(ExprBitOp),
    Cmp(ExprCmp),
    Parenth(Box<ExprParenth>),
}

// parser code
type VIResult<'a> = IResult<&'a str, &'a str, VerboseError<&'a str>>;
type VOIResult<'a, T> = IResult<&'a str, T, VerboseError<&'a str>>;

fn identifier(input: &str) -> VIResult {
    context(
        "identifier",
        recognize(pair(
            alt((cc::alpha1, bc::tag("_"))),
            many0_count(alt((cc::alphanumeric1, bc::tag("_")))),
        )),
    )(input)
}

fn hex_value_u128(input: &str) -> VOIResult<u128> {
    map_res(
        preceded(
            alt((bc::tag("0x"), bc::tag("0X"))),
            recognize(cc::hex_digit1),
        ),
        |out: &str| u128::from_str_radix(out, 16),
    )(input)
}

fn oct_value_u128(input: &str) -> VOIResult<u128> {
    map_res(
        preceded(bc::tag("0"), recognize(cc::oct_digit1)),
        |out: &str| u128::from_str_radix(out, 8),
    )(input)
}

fn bin_value_u128(input: &str) -> VOIResult<u128> {
    map_res(
        preceded(
            alt((bc::tag("0b"), bc::tag("0B"))),
            recognize(many1_count(cc::one_of("01"))),
        ),
        |out: &str| u128::from_str_radix(out, 2),
    )(input)
}

fn uint_value_128bit(input: &str) -> VOIResult<u128> {
    context(
        "128bit_value",
        alt((bin_value_u128, oct_value_u128, hex_value_u128, cc::u128)),
    )(input)
}

fn expr_item(input: &str) -> VOIResult<ExprItem> {
    context(
        "expr_item",
        alt((
            map(uint_value_128bit, |v| ExprItem::IntegerLit(v)),
            map(identifier, |v| ExprItem::Variable(v.to_string())),
            map(expr_parenth, |v| ExprItem::Parenth(Box::new(v))),
        )),
    )(input)
}

fn expr_unary_op(input: &str) -> VOIResult<OpUnary> {
    alt((
        value(OpUnary::OpPlus, bc::tag("+")),
        value(OpUnary::OpMinus, bc::tag("-")),
        value(OpUnary::OpBoolNot, bc::tag("!")),
        value(OpUnary::OpBitNot, bc::tag("~")),
    ))(input)
}

fn expr_unary_arg(input: &str) -> VOIResult<ExprUnaryArg> {
    context(
        "expr_unary_arg",
        alt((
            map(expr_unary, |v| ExprUnaryArg::Unary(Box::new(v))),
            map(expr_parenth, |v| ExprUnaryArg::Parenth(Box::new(v))),
            map(expr_item, |v| ExprUnaryArg::Item(v)),
        )),
    )(input)
}

fn expr_unary(input: &str) -> VOIResult<ExprUnary> {
    context(
        "expr_unary",
        map(
            pair(
                preceded(cc::space0, expr_unary_op),
                preceded(cc::space0, expr_unary_arg),
            ),
            |(op, arg)| ExprUnary { op, arg },
        ),
    )(input)
}

fn expr_muldiv_arg(input: &str) -> VOIResult<ExprMulDivArg> {
    context(
        "expr_muldiv_arg",
        alt((
            map(expr_unary, |v| ExprMulDivArg::Unary(v)),
            map(expr_parenth, |v| ExprMulDivArg::Parenth(Box::new(v))),
            map(expr_item, |v| ExprMulDivArg::Item(v)),
        )),
    )(input)
}

fn expr_muldiv(input: &str) -> VOIResult<ExprMulDiv> {
    context(
        "expr_muldiv",
        map(
            tuple((
                preceded(cc::space0, expr_muldiv_arg),
                preceded(
                    cc::space0,
                    alt((
                        value(OpMulDiv::OpMul, bc::tag("*")),
                        value(OpMulDiv::OpDiv, bc::tag("/")),
                        value(OpMulDiv::OpMod, bc::tag("%")),
                    )),
                ),
                preceded(cc::space0, expr_muldiv_arg),
            )),
            |(arg1, op, arg2)| ExprMulDiv { op, arg1, arg2 },
        ),
    )(input)
}

fn expr_addsub_arg(input: &str) -> VOIResult<ExprAddSubArg> {
    context(
        "expr_addsub_arg",
        alt((
            map(expr_muldiv, |v| ExprAddSubArg::MulDiv(v)),
            map(expr_unary, |v| ExprAddSubArg::Unary(v)),
            map(expr_parenth, |v| ExprAddSubArg::Parenth(Box::new(v))),
            map(expr_item, |v| ExprAddSubArg::Item(v)),
        )),
    )(input)
}

fn expr_addsub(input: &str) -> VOIResult<ExprAddSub> {
    context(
        "expr_addsub",
        map(
            tuple((
                preceded(cc::space0, expr_addsub_arg),
                preceded(
                    cc::space0,
                    alt((value(false, bc::tag("+")), value(true, bc::tag("-")))),
                ),
                preceded(cc::space0, expr_addsub_arg),
            )),
            |(arg1, sub, arg2)| ExprAddSub { sub, arg1, arg2 },
        ),
    )(input)
}

fn expr_shift_arg(input: &str) -> VOIResult<ExprShiftArg> {
    context(
        "expr_shift_arg",
        alt((
            map(expr_addsub, |v| ExprShiftArg::AddSub(v)),
            map(expr_muldiv, |v| ExprShiftArg::MulDiv(v)),
            map(expr_unary, |v| ExprShiftArg::Unary(v)),
            map(expr_parenth, |v| ExprShiftArg::Parenth(Box::new(v))),
            map(expr_item, |v| ExprShiftArg::Item(v)),
        )),
    )(input)
}

fn expr_shift(input: &str) -> VOIResult<ExprShift> {
    context(
        "expr_shift",
        map(
            tuple((
                preceded(cc::space0, expr_shift_arg),
                preceded(
                    cc::space0,
                    alt((
                        value(OpShift::OpShl, bc::tag("<<")),
                        value(OpShift::OpSar, bc::tag(">>>")),
                        value(OpShift::OpShr, bc::tag(">>")),
                    )),
                ),
                preceded(cc::space0, expr_shift_arg),
            )),
            |(arg1, op, arg2)| ExprShift { op, arg1, arg2 },
        ),
    )(input)
}

fn expr_bitop_arg(input: &str) -> VOIResult<ExprBitOpArg> {
    context(
        "expr_bitop_arg",
        alt((
            map(expr_shift, |v| ExprBitOpArg::Shift(v)),
            map(expr_addsub, |v| ExprBitOpArg::AddSub(v)),
            map(expr_muldiv, |v| ExprBitOpArg::MulDiv(v)),
            map(expr_unary, |v| ExprBitOpArg::Unary(v)),
            map(expr_parenth, |v| ExprBitOpArg::Parenth(Box::new(v))),
            map(expr_item, |v| ExprBitOpArg::Item(v)),
        )),
    )(input)
}

fn expr_bitop(input: &str) -> VOIResult<ExprBitOp> {
    context(
        "expr_bitop",
        map(
            tuple((
                preceded(cc::space0, expr_bitop_arg),
                preceded(
                    cc::space0,
                    alt((
                        value(OpBitOp::OpAnd, bc::tag("&")),
                        value(OpBitOp::OpOr, bc::tag("|")),
                        value(OpBitOp::OpXor, bc::tag("^")),
                    )),
                ),
                preceded(cc::space0, expr_bitop_arg),
            )),
            |(arg1, op, arg2)| ExprBitOp { op, arg1, arg2 },
        ),
    )(input)
}

fn expr_cmp_arg(input: &str) -> VOIResult<ExprCmpArg> {
    context(
        "expr_cmp_arg",
        alt((
            map(expr_bitop, |v| ExprCmpArg::BitOp(v)),
            map(expr_shift, |v| ExprCmpArg::Shift(v)),
            map(expr_addsub, |v| ExprCmpArg::AddSub(v)),
            map(expr_muldiv, |v| ExprCmpArg::MulDiv(v)),
            map(expr_unary, |v| ExprCmpArg::Unary(v)),
            map(expr_parenth, |v| ExprCmpArg::Parenth(Box::new(v))),
            map(expr_item, |v| ExprCmpArg::Item(v)),
        )),
    )(input)
}

fn expr_cmp(input: &str) -> VOIResult<ExprCmp> {
    context(
        "expr_cmp",
        map(
            tuple((
                preceded(cc::space0, expr_cmp_arg),
                preceded(
                    cc::space0,
                    alt((
                        value(OpCmp::OpEq, bc::tag("==")),
                        value(OpCmp::OpNe, bc::tag("!=")),
                        value(OpCmp::OpLe, bc::tag("<=")),
                        value(OpCmp::OpLt, bc::tag("<")),
                        value(OpCmp::OpGe, bc::tag(">=")),
                        value(OpCmp::OpGt, bc::tag(">")),
                    )),
                ),
                preceded(cc::space0, expr_cmp_arg),
            )),
            |(arg1, op, arg2)| ExprCmp { op, arg1, arg2 },
        ),
    )(input)
}

fn expr_parenth(input: &str) -> VOIResult<ExprParenth> {
    context(
        "expr_parenth",
        delimited(
            preceded(cc::space0, bc::tag("(")),
            alt((
                map(expr_cmp, |v| ExprParenth::Cmp(v)),
                map(expr_bitop, |v| ExprParenth::BitOp(v)),
                map(expr_shift, |v| ExprParenth::Shift(v)),
                map(expr_addsub, |v| ExprParenth::AddSub(v)),
                map(expr_muldiv, |v| ExprParenth::MulDiv(v)),
                map(expr_unary, |v| ExprParenth::Unary(v)),
                map(expr_parenth, |v| ExprParenth::Parenth(Box::new(v))),
                map(expr_item, |v| ExprParenth::Item(v)),
            )),
            preceded(cc::space0, bc::tag(")")),
        ),
    )(input)
}

fn expr(input: &str) -> VOIResult<Expr> {
    context(
        "expr",
        alt((
            map(expr_cmp, |v| Expr::Cmp(v)),
            map(expr_bitop, |v| Expr::BitOp(v)),
            map(expr_shift, |v| Expr::Shift(v)),
            map(expr_addsub, |v| Expr::AddSub(v)),
            map(expr_muldiv, |v| Expr::MulDiv(v)),
            map(expr_unary, |v| Expr::Unary(v)),
            map(expr_parenth, |v| Expr::Parenth(Box::new(v))),
            map(expr_item, |v| Expr::Item(v)),
        )),
    )(input)
}

// expr parsing

//

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_asm_expr_parse() {
        use ExprItem::*;
        use OpBitOp::*;
        use OpCmp::*;
        use OpMulDiv::*;
        use OpShift::*;
        use OpUnary::*;
        assert_eq!(
            Ok(("", Expr::Item(Variable("ala".to_string())))),
            expr("ala").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok(("", Expr::Item(IntegerLit(48594)))),
            expr("48594").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok(("", Expr::Item(IntegerLit(0x565bf)))),
            expr("0x565bf").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::Unary(ExprUnary {
                    op: OpMinus,
                    arg: IntegerLit(41558)
                })
            )),
            expr("-41558").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::Unary(ExprUnary {
                    op: OpPlus,
                    arg: IntegerLit(41558)
                })
            )),
            expr("+41558").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::Unary(ExprUnary {
                    op: OpBoolNot,
                    arg: IntegerLit(41558)
                })
            )),
            expr("!41558").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::Unary(ExprUnary {
                    op: OpBitNot,
                    arg: IntegerLit(41558)
                })
            )),
            expr("~41558").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::Unary(ExprUnary {
                    op: OpBitNot,
                    arg: IntegerLit(41558)
                })
            )),
            expr(" ~ 41558").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::MulDiv(ExprMulDiv {
                    op: OpMul,
                    arg1: ExprMulDivArg::Item(Variable("a".to_string())),
                    arg2: ExprMulDivArg::Item(Variable("b".to_string()))
                })
            )),
            expr("a*b").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                " ",
                Expr::MulDiv(ExprMulDiv {
                    op: OpMul,
                    arg1: ExprMulDivArg::Item(Variable("a".to_string())),
                    arg2: ExprMulDivArg::Item(Variable("b".to_string()))
                })
            )),
            expr(" a * b ").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                " ",
                Expr::MulDiv(ExprMulDiv {
                    op: OpMul,
                    arg1: ExprMulDivArg::Item(Variable("a".to_string())),
                    arg2: ExprMulDivArg::Unary(ExprUnary {
                        op: OpMinus,
                        arg: Variable("b".to_string()),
                    }),
                })
            )),
            expr(" a * -b ").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                " ",
                Expr::MulDiv(ExprMulDiv {
                    op: OpMul,
                    arg1: ExprMulDivArg::Unary(ExprUnary {
                        op: OpBitNot,
                        arg: Variable("a".to_string()),
                    }),
                    arg2: ExprMulDivArg::Unary(ExprUnary {
                        op: OpMinus,
                        arg: Variable("b".to_string()),
                    }),
                })
            )),
            expr(" ~a * -b ").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::MulDiv(ExprMulDiv {
                    op: OpDiv,
                    arg1: ExprMulDivArg::Item(Variable("ax".to_string())),
                    arg2: ExprMulDivArg::Item(Variable("bx".to_string()))
                })
            )),
            expr("ax/bx").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::MulDiv(ExprMulDiv {
                    op: OpMod,
                    arg1: ExprMulDivArg::Item(Variable("ax".to_string())),
                    arg2: ExprMulDivArg::Item(Variable("bx".to_string()))
                })
            )),
            expr("ax%bx").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::AddSub(ExprAddSub {
                    sub: false,
                    arg1: ExprAddSubArg::Item(Variable("ax".to_string())),
                    arg2: ExprAddSubArg::Item(Variable("bx".to_string()))
                })
            )),
            expr("ax+bx").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::AddSub(ExprAddSub {
                    sub: true,
                    arg1: ExprAddSubArg::Item(Variable("ax".to_string())),
                    arg2: ExprAddSubArg::Item(Variable("bx".to_string()))
                })
            )),
            expr("ax-bx").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::AddSub(ExprAddSub {
                    sub: true,
                    arg1: ExprAddSubArg::Item(Variable("ax".to_string())),
                    arg2: ExprAddSubArg::Unary(ExprUnary {
                        op: OpMinus,
                        arg: Variable("bx".to_string()),
                    })
                })
            )),
            expr("ax--bx").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::Shift(ExprShift {
                    op: OpShl,
                    arg1: ExprShiftArg::Item(Variable("ax".to_string())),
                    arg2: ExprShiftArg::Item(Variable("bx".to_string()))
                })
            )),
            expr("ax<<bx").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::Shift(ExprShift {
                    op: OpShr,
                    arg1: ExprShiftArg::Item(Variable("ax".to_string())),
                    arg2: ExprShiftArg::Item(Variable("bx".to_string()))
                })
            )),
            expr("ax>>bx").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::Shift(ExprShift {
                    op: OpSar,
                    arg1: ExprShiftArg::Item(Variable("ax".to_string())),
                    arg2: ExprShiftArg::Item(Variable("bx".to_string()))
                })
            )),
            expr("ax>>>bx").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::BitOp(ExprBitOp {
                    op: OpAnd,
                    arg1: ExprBitOpArg::Item(Variable("ax".to_string())),
                    arg2: ExprBitOpArg::Item(Variable("bx".to_string()))
                })
            )),
            expr("ax&bx").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::BitOp(ExprBitOp {
                    op: OpOr,
                    arg1: ExprBitOpArg::Item(Variable("ax".to_string())),
                    arg2: ExprBitOpArg::Item(Variable("bx".to_string()))
                })
            )),
            expr("ax|bx").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::BitOp(ExprBitOp {
                    op: OpXor,
                    arg1: ExprBitOpArg::Item(Variable("ax".to_string())),
                    arg2: ExprBitOpArg::Item(Variable("bx".to_string()))
                })
            )),
            expr("ax^bx").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::Cmp(ExprCmp {
                    op: OpEq,
                    arg1: ExprCmpArg::Item(Variable("ax".to_string())),
                    arg2: ExprCmpArg::Item(Variable("bx".to_string()))
                })
            )),
            expr("ax==bx").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::Cmp(ExprCmp {
                    op: OpNe,
                    arg1: ExprCmpArg::Item(Variable("ax".to_string())),
                    arg2: ExprCmpArg::Item(Variable("bx".to_string()))
                })
            )),
            expr("ax!=bx").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::Cmp(ExprCmp {
                    op: OpLt,
                    arg1: ExprCmpArg::Item(Variable("ax".to_string())),
                    arg2: ExprCmpArg::Item(Variable("bx".to_string()))
                })
            )),
            expr("ax<bx").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::Cmp(ExprCmp {
                    op: OpLe,
                    arg1: ExprCmpArg::Item(Variable("ax".to_string())),
                    arg2: ExprCmpArg::Item(Variable("bx".to_string()))
                })
            )),
            expr("ax<=bx").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::Cmp(ExprCmp {
                    op: OpGt,
                    arg1: ExprCmpArg::Item(Variable("ax".to_string())),
                    arg2: ExprCmpArg::Item(Variable("bx".to_string()))
                })
            )),
            expr("ax>bx").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::Cmp(ExprCmp {
                    op: OpGe,
                    arg1: ExprCmpArg::Item(Variable("ax".to_string())),
                    arg2: ExprCmpArg::Item(Variable("bx".to_string()))
                })
            )),
            expr("ax>=bx").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::Parenth(Box::new(ExprParenth::AddSub(ExprAddSub {
                    sub: true,
                    arg1: ExprAddSubArg::Item(Variable("ax".to_string())),
                    arg2: ExprAddSubArg::Item(Variable("bx".to_string()))
                })))
            )),
            expr("(ax-bx)").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::Parenth(Box::new(ExprParenth::AddSub(ExprAddSub {
                    sub: true,
                    arg1: ExprAddSubArg::Item(Variable("ax".to_string())),
                    arg2: ExprAddSubArg::Item(Variable("bx".to_string()))
                })))
            )),
            expr("  (  ax   -  bx  )").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::AddSub(ExprAddSub {
                    sub: false,
                    arg1: ExprAddSubArg::MulDiv(ExprMulDiv {
                        op: OpMul,
                        arg1: ExprMulDivArg::Item(Variable("ax".to_string())),
                        arg2: ExprMulDivArg::Item(Variable("cx".to_string()))
                    }),
                    arg2: ExprAddSubArg::MulDiv(ExprMulDiv {
                        op: OpMul,
                        arg1: ExprMulDivArg::Item(Variable("bx".to_string())),
                        arg2: ExprMulDivArg::Item(Variable("dx".to_string()))
                    }),
                })
            )),
            expr("ax*cx+bx*dx").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "  ",
                Expr::AddSub(ExprAddSub {
                    sub: false,
                    arg1: ExprAddSubArg::MulDiv(ExprMulDiv {
                        op: OpDiv,
                        arg1: ExprMulDivArg::Item(Variable("ax".to_string())),
                        arg2: ExprMulDivArg::Item(Variable("cx".to_string()))
                    }),
                    arg2: ExprAddSubArg::MulDiv(ExprMulDiv {
                        op: OpMul,
                        arg1: ExprMulDivArg::Item(Variable("bx".to_string())),
                        arg2: ExprMulDivArg::Item(Variable("dx".to_string()))
                    }),
                })
            )),
            expr("  ax / cx  +  bx *  dx  ").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::Cmp(ExprCmp {
                    op: OpNe,
                    arg1: ExprCmpArg::AddSub(ExprAddSub {
                        sub: false,
                        arg1: ExprAddSubArg::MulDiv(ExprMulDiv {
                            op: OpMul,
                            arg1: ExprMulDivArg::Item(Variable("ax".to_string())),
                            arg2: ExprMulDivArg::Item(Variable("cx".to_string()))
                        }),
                        arg2: ExprAddSubArg::MulDiv(ExprMulDiv {
                            op: OpMul,
                            arg1: ExprMulDivArg::Item(Variable("bx".to_string())),
                            arg2: ExprMulDivArg::Item(Variable("dx".to_string()))
                        }),
                    }),
                    arg2: ExprCmpArg::AddSub(ExprAddSub {
                        sub: true,
                        arg1: ExprAddSubArg::MulDiv(ExprMulDiv {
                            op: OpMul,
                            arg1: ExprMulDivArg::Item(Variable("e".to_string())),
                            arg2: ExprMulDivArg::Item(Variable("g".to_string()))
                        }),
                        arg2: ExprAddSubArg::Item(Variable("h".to_string())),
                    }),
                })
            )),
            expr("ax*cx+bx*dx != e*g-h").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::Cmp(ExprCmp {
                    op: OpNe,
                    arg1: ExprCmpArg::AddSub(ExprAddSub {
                        sub: false,
                        arg1: ExprAddSubArg::MulDiv(ExprMulDiv {
                            op: OpMul,
                            arg1: ExprMulDivArg::Item(Variable("ax".to_string())),
                            arg2: ExprMulDivArg::Item(Variable("cx".to_string()))
                        }),
                        arg2: ExprAddSubArg::MulDiv(ExprMulDiv {
                            op: OpMod,
                            arg1: ExprMulDivArg::Item(Variable("bx".to_string())),
                            arg2: ExprMulDivArg::Item(Variable("dx".to_string()))
                        }),
                    }),
                    arg2: ExprCmpArg::AddSub(ExprAddSub {
                        sub: true,
                        arg1: ExprAddSubArg::MulDiv(ExprMulDiv {
                            op: OpMul,
                            arg1: ExprMulDivArg::Item(Variable("e".to_string())),
                            arg2: ExprMulDivArg::Item(Variable("g".to_string()))
                        }),
                        arg2: ExprAddSubArg::Item(Variable("h".to_string())),
                    }),
                })
            )),
            expr("ax  *  cx  + bx %dx  != e   * g -h").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::BitOp(ExprBitOp {
                    op: OpAnd,
                    arg1: ExprBitOpArg::AddSub(ExprAddSub {
                        sub: false,
                        arg1: ExprAddSubArg::MulDiv(ExprMulDiv {
                            op: OpMul,
                            arg1: ExprMulDivArg::Item(Variable("ax".to_string())),
                            arg2: ExprMulDivArg::Item(Variable("cx".to_string()))
                        }),
                        arg2: ExprAddSubArg::MulDiv(ExprMulDiv {
                            op: OpMod,
                            arg1: ExprMulDivArg::Item(Variable("bx".to_string())),
                            arg2: ExprMulDivArg::Item(Variable("dx".to_string()))
                        }),
                    }),
                    arg2: ExprBitOpArg::AddSub(ExprAddSub {
                        sub: true,
                        arg1: ExprAddSubArg::MulDiv(ExprMulDiv {
                            op: OpMul,
                            arg1: ExprMulDivArg::Item(Variable("e".to_string())),
                            arg2: ExprMulDivArg::Item(Variable("g".to_string()))
                        }),
                        arg2: ExprAddSubArg::Item(Variable("h".to_string())),
                    }),
                })
            )),
            expr("ax  *  cx  + bx %dx  & e   * g -h").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::BitOp(ExprBitOp {
                    op: OpAnd,
                    arg1: ExprBitOpArg::AddSub(ExprAddSub {
                        sub: false,
                        arg1: ExprAddSubArg::MulDiv(ExprMulDiv {
                            op: OpMul,
                            arg1: ExprMulDivArg::Item(Variable("ax".to_string())),
                            arg2: ExprMulDivArg::Item(Variable("cx".to_string()))
                        }),
                        arg2: ExprAddSubArg::MulDiv(ExprMulDiv {
                            op: OpMod,
                            arg1: ExprMulDivArg::Item(Variable("bx".to_string())),
                            arg2: ExprMulDivArg::Item(Variable("dx".to_string()))
                        }),
                    }),
                    arg2: ExprBitOpArg::Shift(ExprShift {
                        op: OpShr,
                        arg1: ExprShiftArg::Item(Variable("e".to_string())),
                        arg2: ExprShiftArg::MulDiv(ExprMulDiv {
                            op: OpMul,
                            arg1: ExprMulDivArg::Item(Variable("g".to_string())),
                            arg2: ExprMulDivArg::Item(Variable("h".to_string()))
                        }),
                    }),
                })
            )),
            expr("ax  *  cx  + bx %dx  & e  >> g * h").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::MulDiv(ExprMulDiv {
                    op: OpMul,
                    arg1: ExprMulDivArg::Parenth(Box::new(ExprParenth::AddSub(ExprAddSub {
                        sub: false,
                        arg1: ExprAddSubArg::Item(Variable("ax".to_string())),
                        arg2: ExprAddSubArg::Item(Variable("cx".to_string()))
                    }))),
                    arg2: ExprMulDivArg::Parenth(Box::new(ExprParenth::AddSub(ExprAddSub {
                        sub: true,
                        arg1: ExprAddSubArg::Item(Variable("bx".to_string())),
                        arg2: ExprAddSubArg::Item(Variable("dx".to_string()))
                    }))),
                })
            )),
            expr("(ax+cx)*(bx-dx)").map_err(|e| e.to_string()),
        );
        assert_eq!(
            Ok((
                "",
                Expr::Parenth(Box::new(ExprParenth::MulDiv(ExprMulDiv {
                    op: OpMul,
                    arg1: ExprMulDivArg::Parenth(Box::new(ExprParenth::AddSub(ExprAddSub {
                        sub: false,
                        arg1: ExprAddSubArg::Item(Variable("ax".to_string())),
                        arg2: ExprAddSubArg::Item(Variable("cx".to_string()))
                    }))),
                    arg2: ExprMulDivArg::Parenth(Box::new(ExprParenth::AddSub(ExprAddSub {
                        sub: true,
                        arg1: ExprAddSubArg::Item(Variable("bx".to_string())),
                        arg2: ExprAddSubArg::Item(Variable("dx".to_string()))
                    }))),
                })))
            )),
            expr("((ax+cx)*(bx-dx))").map_err(|e| e.to_string()),
        );
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args();
    args.next().unwrap();
    let arg_tbl = args.take(2).collect::<Vec<_>>();
    if arg_tbl.len() >= 2 {
        let input_path = &arg_tbl[0];
        let output_path = &arg_tbl[1];
        let input = fs::read_to_string(input_path)?;
        // match parse_source_code(&input) {
        //     Ok((_, stmts)) => {
        //         fs::write(output_path, assemble(&stmts)?)?;
        //     }
        //     Err(e) => {
        //         match e {
        //             nom::Err::Error(e) | nom::Err::Failure(e) => {
        //                 eprintln!("{}", convert_error(input.as_str(), e));
        //                 return Err("Failure while parsing".into());
        //             }
        //             e => {
        //                 eprintln!("{}", e);
        //                 return Err("Failure while parsing".into());
        //             }
        //         };
        //     }
        // }
    } else {
        eprintln!("Usage: blabla_cpu_asm input output");
    }
    Ok(())
}
