use std::collections::BTreeMap;
use std::env;
use std::fmt::Debug;
use std::fs;

use nom::{
    IResult, branch::*, bytes::complete as bc, character::complete as cc, character::*,
    combinator::*, error::*, multi::*, sequence::*,
};

#[derive(Clone, Debug, PartialEq, Eq)]
struct LabelDef(String);

#[derive(Clone, Debug, PartialEq, Eq)]
struct VariableDef(String, String);

#[derive(Clone, Debug, PartialEq, Eq)]
struct Operand(String);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Abs2Mnemonic {
    InstrXor,
    InstrAdc,
    InstrSbc,
    InstrAnd,
    InstrOr,
    InstrMov,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RelMnemonic {
    InstrBcc,
    InstrBne,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AbsMnemonic {
    InstrPush,
    InstrJmp,
    InstrPop,
    InstrRor,
    InstrLdsp,
    InstrWlen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ImmMnemonic {
    InstrPush,
    InstrCall,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ImplMnemonic {
    InstrRet,
    InstrClc,
    InstrSec,
    InstrStop,
    InstrStop2,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Instruction {
    MovIndInstr {
        a: Operand,
        b: Operand,
    },
    Abs2Instr {
        mnem: Abs2Mnemonic,
        a: Operand,
        b: Operand,
    },
    MovImmInstr {
        a: Operand,
        b: Operand,
    },
    RelInstr {
        mnem: RelMnemonic,
        a: Operand,
    },
    AbsInstr {
        mnem: AbsMnemonic,
        a: Operand,
    },
    ImmInstr {
        mnem: ImmMnemonic,
        a: Operand,
    },
    ImplInstr {
        mnem: ImplMnemonic,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Argument(String);

#[derive(Clone, Debug, PartialEq, Eq)]
enum Directive {
    BitBits(Argument),
    Align(Argument),
    Byte(Vec<Argument>),
    Int8(Vec<Argument>),
    Word(Vec<Argument>),
    Int16(Vec<Argument>),
    Dword(Vec<Argument>),
    Int32(Vec<Argument>),
    Qword(Vec<Argument>),
    Int64(Vec<Argument>),
    Mint(Vec<Argument>),
    Skip(Argument, Argument),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Statement {
    LabelDef(LabelDef),
    VariableDef(VariableDef),
    Directive(Directive),
    Instr(Instruction),
}

//
// history of assignment:
// labels only once defined.
// Conditional jumps can use signed immediate variables.
// Used variable must be defined. Variables can be defined multiple times.

pub struct Expr<'a> {
    input: &'a str,
    value: Option<i64>,
}

// parser code
type VIResult<'a> = IResult<&'a str, &'a str, VerboseError<&'a str>>;
type VOIResult<'a, T> = IResult<&'a str, T, VerboseError<&'a str>>;

fn identifier(input: &str) -> VIResult {
    context(
        "identifier",
        recognize(pair(
            alt((cc::alpha1, bc::tag("_"))),
            many0_count(alt((cc::alphanumeric1, bc::tag("$"), bc::tag("_")))),
        )),
    )(input)
}

fn expr(input: &str) -> VIResult {
    context(
        "expr",
        bc::take_while(|c: char| {
            c.is_alphanumeric()
                || c == ' '
                || c == '\t'
                || c == '_'
                || c == '+'
                || c == '-'
                || c == '*'
                || c == '/'
                || c == '%'
                || c == '('
                || c == ')'
                || c == '&'
                || c == '^'
                || c == '|'
                || c == '!'
                || c == '~'
                || c == '='
                || c == '<'
                || c == '>'
        }),
    )(input)
}

pub fn empty_or_comment(input: &str) -> VOIResult<()> {
    value(
        (),
        many0_count(alt((
            value(
                (),
                tuple((
                    cc::space0,
                    cc::char('#'),
                    cc::not_line_ending,
                    cc::line_ending,
                )),
            ),
            value((), pair(cc::space0, cc::line_ending)),
        ))),
    )(input)
}

fn parse_label_def(input: &str) -> VOIResult<LabelDef> {
    context(
        "label_def",
        map(
            terminated(
                preceded(cc::space0, identifier),
                preceded(cc::space0, bc::tag(":")),
            ),
            |x| LabelDef(x.to_string()),
        ),
    )(input)
}

fn parse_variable_def(input: &str) -> VOIResult<VariableDef> {
    context(
        "variable_def",
        map(
            separated_pair(
                preceded(cc::space0, identifier),
                preceded(cc::space0, bc::tag("=")),
                preceded(cc::space0, expr),
            ),
            |(n, v)| VariableDef(n.to_string(), v.to_string()),
        ),
    )(input)
}

fn parse_comma(input: &str) -> VOIResult<()> {
    value((), tuple((cc::space0, bc::tag(","), cc::space0)))(input)
}

fn abs2_mnemonic(input: &str) -> VOIResult<Abs2Mnemonic> {
    context(
        "abs2_mnemonic",
        alt((
            value(Abs2Mnemonic::InstrXor, bc::tag("xor")),
            value(Abs2Mnemonic::InstrAdc, bc::tag("adc")),
            value(Abs2Mnemonic::InstrSbc, bc::tag("sbc")),
            value(Abs2Mnemonic::InstrAnd, bc::tag("and")),
            value(Abs2Mnemonic::InstrOr, bc::tag("or")),
            value(Abs2Mnemonic::InstrMov, bc::tag("mov")),
        )),
    )(input)
}

fn rel_mnemonic(input: &str) -> VOIResult<RelMnemonic> {
    context(
        "rel_mnemonic",
        alt((
            value(RelMnemonic::InstrBcc, bc::tag("bcc")),
            value(RelMnemonic::InstrBne, bc::tag("bne")),
        )),
    )(input)
}

fn abs_mnemonic(input: &str) -> VOIResult<AbsMnemonic> {
    context(
        "abs_mnemonic",
        alt((
            value(AbsMnemonic::InstrPush, bc::tag("push")),
            value(AbsMnemonic::InstrJmp, bc::tag("jmp")),
            value(AbsMnemonic::InstrPop, bc::tag("pop")),
            value(AbsMnemonic::InstrRor, bc::tag("ror")),
            value(AbsMnemonic::InstrLdsp, bc::tag("ldsp")),
            value(AbsMnemonic::InstrWlen, bc::tag("wlen")),
        )),
    )(input)
}

fn imm_mnemonic(input: &str) -> VOIResult<ImmMnemonic> {
    context(
        "imm_mnemonic",
        alt((
            value(ImmMnemonic::InstrPush, bc::tag("push")),
            value(ImmMnemonic::InstrCall, bc::tag("call")),
        )),
    )(input)
}

fn impl_mnemonic(input: &str) -> VOIResult<ImplMnemonic> {
    context(
        "impl_mnemonic",
        alt((
            value(ImplMnemonic::InstrRet, bc::tag("ret")),
            value(ImplMnemonic::InstrClc, bc::tag("clc")),
            value(ImplMnemonic::InstrSec, bc::tag("sec")),
            value(ImplMnemonic::InstrStop2, bc::tag("stop2")),
            value(ImplMnemonic::InstrStop, bc::tag("stop")),
        )),
    )(input)
}

fn ind_operand(input: &str) -> VOIResult<Operand> {
    context(
        "ind_operand",
        map(
            delimited(
                preceded(cc::space0, bc::tag("[[")),
                preceded(cc::space0, expr),
                preceded(cc::space0, bc::tag("]]")),
            ),
            |v| Operand(v.to_string()),
        ),
    )(input)
}

fn abs_operand(input: &str) -> VOIResult<Operand> {
    context(
        "abs_operand",
        map(
            delimited(
                preceded(cc::space0, bc::tag("[")),
                preceded(cc::space0, expr),
                preceded(cc::space0, bc::tag("]")),
            ),
            |v| Operand(v.to_string()),
        ),
    )(input)
}

fn imm_operand(input: &str) -> VOIResult<Operand> {
    context(
        "abs_operand",
        map(preceded(cc::space0, expr), |v| Operand(v.to_string())),
    )(input)
}

fn parse_instruction(input: &str) -> VOIResult<Instruction> {
    context(
        "instruction",
        alt((
            map(
                tuple((
                    preceded(cc::space0, bc::tag("mov")),
                    preceded(cc::space0, ind_operand),
                    preceded(parse_comma, ind_operand),
                )),
                |(_, a, b)| Instruction::MovIndInstr { a, b },
            ),
            map(
                tuple((
                    preceded(cc::space0, abs2_mnemonic),
                    preceded(cc::space0, abs_operand),
                    preceded(parse_comma, abs_operand),
                )),
                |(mnem, a, b)| Instruction::Abs2Instr { mnem, a, b },
            ),
            map(
                tuple((
                    preceded(cc::space0, rel_mnemonic),
                    preceded(cc::space0, imm_operand),
                )),
                |(mnem, a)| Instruction::RelInstr { mnem, a },
            ),
            map(
                tuple((
                    preceded(cc::space0, abs_mnemonic),
                    preceded(cc::space0, abs_operand),
                )),
                |(mnem, a)| Instruction::AbsInstr { mnem, a },
            ),
            map(
                tuple((
                    preceded(cc::space0, bc::tag("mov")),
                    preceded(cc::space0, abs_operand),
                    preceded(parse_comma, imm_operand),
                )),
                |(_, a, b)| Instruction::MovImmInstr { a, b },
            ),
            map(
                tuple((
                    preceded(cc::space0, imm_mnemonic),
                    preceded(cc::space0, imm_operand),
                )),
                |(mnem, a)| Instruction::ImmInstr { mnem, a },
            ),
            map(preceded(cc::space0, impl_mnemonic), |mnem| {
                Instruction::ImplInstr { mnem }
            }),
        )),
    )(input)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_instruction() {
        assert_eq!(
            Instruction::MovIndInstr {
                a: Operand("xx + b".to_string()),
                b: Operand("yy + c".to_string())
            },
            parse_instruction("mov [[xx + b]], [[yy + c]]").unwrap().1,
        );
        assert_eq!(
            Instruction::MovIndInstr {
                a: Operand("xx + b  ".to_string()),
                b: Operand("yy + c  ".to_string())
            },
            parse_instruction("  mov   [[  xx + b  ]]  , [[  yy + c  ]]   ")
                .unwrap()
                .1,
        );
        assert_eq!(
            Instruction::Abs2Instr {
                mnem: Abs2Mnemonic::InstrXor,
                a: Operand("xx * b".to_string()),
                b: Operand("yy + c".to_string())
            },
            parse_instruction("xor [xx * b], [yy + c]").unwrap().1,
        );
        assert_eq!(
            Instruction::Abs2Instr {
                mnem: Abs2Mnemonic::InstrXor,
                a: Operand("xx * b   ".to_string()),
                b: Operand("yy + c  ".to_string())
            },
            parse_instruction("  xor   [   xx * b   ]   , [  yy + c  ]    ")
                .unwrap()
                .1,
        );
        assert_eq!(
            Instruction::Abs2Instr {
                mnem: Abs2Mnemonic::InstrAdc,
                a: Operand("xx * b".to_string()),
                b: Operand("yy + c".to_string())
            },
            parse_instruction("adc [xx * b], [yy + c]").unwrap().1,
        );
        assert_eq!(
            Instruction::Abs2Instr {
                mnem: Abs2Mnemonic::InstrSbc,
                a: Operand("xx * b".to_string()),
                b: Operand("yy + c".to_string())
            },
            parse_instruction("sbc [xx * b], [yy + c]").unwrap().1,
        );
        assert_eq!(
            Instruction::Abs2Instr {
                mnem: Abs2Mnemonic::InstrAnd,
                a: Operand("xx * b".to_string()),
                b: Operand("yy + c".to_string())
            },
            parse_instruction("and [xx * b], [yy + c]").unwrap().1,
        );
        assert_eq!(
            Instruction::Abs2Instr {
                mnem: Abs2Mnemonic::InstrOr,
                a: Operand("xx * b".to_string()),
                b: Operand("yy + c".to_string())
            },
            parse_instruction("or [xx * b], [yy + c]").unwrap().1,
        );
        assert_eq!(
            Instruction::Abs2Instr {
                mnem: Abs2Mnemonic::InstrMov,
                a: Operand("xx * b".to_string()),
                b: Operand("yy + c".to_string())
            },
            parse_instruction("mov [xx * b], [yy + c]").unwrap().1,
        );
        assert_eq!(
            Instruction::MovImmInstr {
                a: Operand("xx * b".to_string()),
                b: Operand("yy + c".to_string())
            },
            parse_instruction("mov [xx * b], yy + c").unwrap().1,
        );
        assert_eq!(
            Instruction::MovImmInstr {
                a: Operand("xx * b".to_string()),
                b: Operand("yy + c   ".to_string())
            },
            parse_instruction("   mov[xx * b],yy + c   ").unwrap().1,
        );
        assert_eq!(
            Instruction::RelInstr {
                mnem: RelMnemonic::InstrBcc,
                a: Operand("ddc".to_string()),
            },
            parse_instruction("bcc ddc").unwrap().1,
        );
        assert_eq!(
            Instruction::RelInstr {
                mnem: RelMnemonic::InstrBcc,
                a: Operand("ddc   ".to_string()),
            },
            parse_instruction("   bcc   ddc   ").unwrap().1,
        );
        assert_eq!(
            Instruction::RelInstr {
                mnem: RelMnemonic::InstrBne,
                a: Operand("ddc".to_string()),
            },
            parse_instruction("bne ddc").unwrap().1,
        );
        assert_eq!(
            Instruction::AbsInstr {
                mnem: AbsMnemonic::InstrPush,
                a: Operand("af/df".to_string()),
            },
            parse_instruction("push [af/df]").unwrap().1,
        );
        assert_eq!(
            Instruction::AbsInstr {
                mnem: AbsMnemonic::InstrPush,
                a: Operand("af/df".to_string()),
            },
            parse_instruction("   push[af/df]   ").unwrap().1,
        );
        assert_eq!(
            Instruction::AbsInstr {
                mnem: AbsMnemonic::InstrJmp,
                a: Operand("af/df".to_string()),
            },
            parse_instruction("jmp [af/df]").unwrap().1,
        );
        assert_eq!(
            Instruction::AbsInstr {
                mnem: AbsMnemonic::InstrPop,
                a: Operand("af/df".to_string()),
            },
            parse_instruction("pop [af/df]").unwrap().1,
        );
        assert_eq!(
            Instruction::AbsInstr {
                mnem: AbsMnemonic::InstrRor,
                a: Operand("af/df".to_string()),
            },
            parse_instruction("ror [af/df]").unwrap().1,
        );
        assert_eq!(
            Instruction::AbsInstr {
                mnem: AbsMnemonic::InstrLdsp,
                a: Operand("af/df".to_string()),
            },
            parse_instruction("ldsp [af/df]").unwrap().1,
        );
        assert_eq!(
            Instruction::AbsInstr {
                mnem: AbsMnemonic::InstrWlen,
                a: Operand("af/df".to_string()),
            },
            parse_instruction("wlen [af/df]").unwrap().1,
        );
        assert_eq!(
            Instruction::ImmInstr {
                mnem: ImmMnemonic::InstrPush,
                a: Operand("fgfgf".to_string()),
            },
            parse_instruction("push fgfgf").unwrap().1,
        );
        assert_eq!(
            Instruction::ImmInstr {
                mnem: ImmMnemonic::InstrPush,
                a: Operand("fgfgf    ".to_string()),
            },
            parse_instruction("  push   fgfgf    ").unwrap().1,
        );
        assert_eq!(
            Instruction::ImmInstr {
                mnem: ImmMnemonic::InstrCall,
                a: Operand("fgfgf".to_string()),
            },
            parse_instruction("call fgfgf").unwrap().1,
        );
        assert_eq!(
            Instruction::ImplInstr {
                mnem: ImplMnemonic::InstrRet
            },
            parse_instruction("ret").unwrap().1,
        );
        assert_eq!(
            Instruction::ImplInstr {
                mnem: ImplMnemonic::InstrRet
            },
            parse_instruction("   ret    ").unwrap().1,
        );
        assert_eq!(
            Instruction::ImplInstr {
                mnem: ImplMnemonic::InstrClc
            },
            parse_instruction("clc").unwrap().1,
        );
        assert_eq!(
            Instruction::ImplInstr {
                mnem: ImplMnemonic::InstrSec
            },
            parse_instruction("sec").unwrap().1,
        );
        assert_eq!(
            Instruction::ImplInstr {
                mnem: ImplMnemonic::InstrStop
            },
            parse_instruction("stop").unwrap().1,
        );
        assert_eq!(
            Instruction::ImplInstr {
                mnem: ImplMnemonic::InstrStop2
            },
            parse_instruction("stop2").unwrap().1,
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
