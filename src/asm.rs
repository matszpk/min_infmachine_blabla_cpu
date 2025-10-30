use std::collections::HashMap;
use std::env;
use std::fmt::{Debug, Display, Formatter};
use std::fs;
use std::rc::Rc;

use nom::{
    self, IResult, branch::*, bytes::complete as bc, character::complete as cc, combinator::*,
    error::*, multi::*, sequence::*,
};
use nom_span::Spanned;

use somni_expr::{Context, TypeSet128};

// Assembler:
// Symbols are labels and variables. Variables are used only while assemblying and they are
// symbols with values (likewise labels).
// Special label is '__pc__' or '$'. It is current position.
// __pc__ is current position points to nibble (4-bit word) in generated code.
// Variables can be defined multiple times. Labels and variables can defined later after
// first usage. They will be resolved later and code changes going to be applied.
//
// BUG: If variable depends on other label of variable and first and second not resolved
// at first usage then calculation includes later value of other defined variable at
// defined at first usage of first variable.
//
// Directives aligns current position to byte.
// Labels and variables identifier are C language  style identifiers
// (first character is '_' or alphabetic and next can be '_', alphanumeric).
// Directives:
// .bits BITS - specify minimal number of bits for machine. It must be power of 2.
// This directive must be first before instruction or other directive.
// .align ALIGN[, FILL] - aligns position to given ALIGN-byte boundary with filling by FILL
// byte value.
// .skip OFFSET[, FILL] - skips position by OFFSET with filling by FILL byte value.
// Offset must be non-negative.
// .space OFFSET[, FILL] - same as .skip.
// .string 'string1',.... - put strings in UTF-8.
// .include 'file' - include file to source.
// .if COND/.else/.endif - conditional.
// .error 'error' - throw user error.
// Data directives:
// directive DATA0,DATA1,...... - put to code data.
// '.byte', '.int8' - put bytes. Element are bytes.
// '.word', '.int16' - put words. Element are 16-bit words.
// '.dword', '.int32' - put double words. Element are 32-bit words.
// '.qword', '.int64' - put quad words. Element are 64-bit words.
// '.oword', '.int128' - put octo words. Element are 128-bit words.
// '.mword', '.mint' - put machine words. Element are machine bit words.
//
// Mnemonic are in lowercase.
// Instruction formats:
// mov [[dest]], [[source]]
// xor [dest], [source]
// adc [dest], [source]
// sbc [dest], [source]
// and [dest], [source]
// or [dest], [source]
// mov [dest], [source]
// mov [dest], value
// push [source]
// jmp [addr]
// pop [dest]
// push value
// bcc code_pos
// bne code_pos
// call code_pos
// ror [dest]
// ldsp [dest]
// wlen [dest]
// ret
// clc
// sec
// stop
// stop2
// 'dest' is destination, 'source' source, 'value' is immediate value, 'code_pos' code position,
// 'addr' - address (for indirect address).

//
// history of assignment:
// labels only once defined.
// Conditional jumps can use signed immediate variables.
// Used variable can be undefined and they can be resolved later.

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DataDirective {
    DataByte,
    DataWord,
    DataDword,
    DataQword,
    DataOword,
    DataMword,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Directive {
    Bits(Argument),
    Align(Argument, Option<Argument>),
    Data(DataDirective, Vec<Argument>),
    Skip(Argument, Option<Argument>),
    StringData(Vec<String>),
    CondIf(Argument),
    CondElse,
    CondEndif,
    Include(String),
    ErrorDir(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Statement {
    LabelDef(LabelDef),
    VariableDef(VariableDef),
    Directive(Directive),
    Instr(Instruction),
}

type Span<'a> = Spanned<&'a str>;

// parser code
type VIResult<'a> = IResult<Span<'a>, Span<'a>, VerboseError<Span<'a>>>;
type VOIResult<'a, T> = IResult<Span<'a>, T, VerboseError<Span<'a>>>;

#[derive(thiserror::Error, Debug)]
enum SourceError<'a> {
    #[error("NOM: {0:?}")]
    Nom(VerboseError<Span<'a>>),
    #[error("IO: {0}")]
    IO(String, std::io::Error),
    #[error("Include: {0}: {1}")]
    Include(String, String),
    #[error("Include depth too big")]
    IncludeDepthTooBig,
}

type FinalVOIResult<'a, T> = IResult<Span<'a>, T, SourceError<'a>>;

fn identifier(input: Span<'_>) -> VIResult<'_> {
    context(
        "identifier",
        recognize(pair(
            alt((cc::alpha1, bc::tag("_"))),
            many0_count(alt((cc::alphanumeric1, bc::tag("_")))),
        )),
    )(input)
}

fn escaped_string(input: Span<'_>) -> VOIResult<'_, String> {
    context(
        "parse_string",
        map(
            delimited(
                bc::tag("'"),
                many0(alt((
                    value('\\', bc::tag("\\\\")),
                    value('\'', bc::tag("\\'")),
                    value('\r', bc::tag("\\r")),
                    value('\n', bc::tag("\\n")),
                    value('\t', bc::tag("\\t")),
                    cc::none_of("\r\n'"),
                ))),
                bc::tag("'"),
            ),
            |v| String::from_iter(v),
        ),
    )(input)
}

fn parse_expr(input: Span<'_>) -> VOIResult<'_, String> {
    context(
        "parse_expr",
        map(
            bc::take_while1(|c: char| {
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
                    || c == '$'
            }),
            |x: Span<'_>| x.data().replace("-", " -").replace("$", " __pc__ "),
        ),
    )(input)
}

pub fn empty_or_comment(input: Span<'_>) -> VOIResult<'_, ()> {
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

fn parse_label_def(input: Span<'_>) -> VOIResult<'_, LabelDef> {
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

fn parse_variable_def(input: Span<'_>) -> VOIResult<'_, VariableDef> {
    context(
        "variable_def",
        map(
            separated_pair(
                preceded(cc::space0, identifier),
                preceded(cc::space0, bc::tag("=")),
                preceded(cc::space0, parse_expr),
            ),
            |(n, v)| VariableDef(n.to_string(), v.to_string()),
        ),
    )(input)
}

fn parse_comma(input: Span<'_>) -> VOIResult<'_, ()> {
    value((), tuple((cc::space0, bc::tag(","), cc::space0)))(input)
}

fn abs2_mnemonic(input: Span<'_>) -> VOIResult<'_, Abs2Mnemonic> {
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

fn rel_mnemonic(input: Span<'_>) -> VOIResult<'_, RelMnemonic> {
    context(
        "rel_mnemonic",
        alt((
            value(RelMnemonic::InstrBcc, bc::tag("bcc")),
            value(RelMnemonic::InstrBne, bc::tag("bne")),
        )),
    )(input)
}

fn abs_mnemonic(input: Span<'_>) -> VOIResult<'_, AbsMnemonic> {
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

fn imm_mnemonic(input: Span<'_>) -> VOIResult<'_, ImmMnemonic> {
    context(
        "imm_mnemonic",
        alt((
            value(ImmMnemonic::InstrPush, bc::tag("push")),
            value(ImmMnemonic::InstrCall, bc::tag("call")),
        )),
    )(input)
}

fn impl_mnemonic(input: Span<'_>) -> VOIResult<'_, ImplMnemonic> {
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

fn ind_operand(input: Span<'_>) -> VOIResult<'_, Operand> {
    context(
        "ind_operand",
        map(
            delimited(
                preceded(cc::space0, bc::tag("[[")),
                preceded(cc::space0, parse_expr),
                preceded(cc::space0, bc::tag("]]")),
            ),
            |v| Operand(v.to_string()),
        ),
    )(input)
}

fn abs_operand(input: Span<'_>) -> VOIResult<'_, Operand> {
    context(
        "abs_operand",
        map(
            delimited(
                preceded(cc::space0, bc::tag("[")),
                preceded(cc::space0, parse_expr),
                preceded(cc::space0, bc::tag("]")),
            ),
            |v| Operand(v.to_string()),
        ),
    )(input)
}

fn imm_operand(input: Span<'_>) -> VOIResult<'_, Operand> {
    context(
        "abs_operand",
        map(preceded(cc::space0, parse_expr), |v| Operand(v.to_string())),
    )(input)
}

fn parse_instruction(input: Span<'_>) -> VOIResult<'_, Instruction> {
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

fn argument(input: Span<'_>) -> VOIResult<'_, Argument> {
    context(
        "argument",
        map(preceded(cc::space0, parse_expr), |v| {
            Argument(v.to_string())
        }),
    )(input)
}

fn data_directive(input: Span<'_>) -> VOIResult<'_, DataDirective> {
    context(
        "data_directive",
        alt((
            value(DataDirective::DataByte, bc::tag(".byte")),
            value(DataDirective::DataWord, bc::tag(".word")),
            value(DataDirective::DataDword, bc::tag(".dword")),
            value(DataDirective::DataQword, bc::tag(".qword")),
            value(DataDirective::DataOword, bc::tag(".oword")),
            value(DataDirective::DataMword, bc::tag(".mword")),
            value(DataDirective::DataByte, bc::tag(".int8")),
            value(DataDirective::DataWord, bc::tag(".int16")),
            value(DataDirective::DataDword, bc::tag(".int32")),
            value(DataDirective::DataQword, bc::tag(".int64")),
            value(DataDirective::DataOword, bc::tag(".int128")),
            value(DataDirective::DataMword, bc::tag(".mint")),
        )),
    )(input)
}

fn parse_directive(input: Span<'_>) -> VOIResult<'_, Directive> {
    context(
        "directive",
        alt((
            map(
                tuple((
                    preceded(cc::space0, bc::tag(".bits")),
                    preceded(cc::space0, argument),
                )),
                |(_, a)| Directive::Bits(a),
            ),
            map(
                tuple((
                    preceded(cc::space0, bc::tag(".align")),
                    preceded(cc::space0, argument),
                    opt(preceded(parse_comma, argument)),
                )),
                |(_, a, b)| Directive::Align(a, b),
            ),
            map(
                tuple((
                    preceded(cc::space0, alt((bc::tag(".skip"), bc::tag(".space")))),
                    preceded(cc::space0, argument),
                    opt(preceded(parse_comma, argument)),
                )),
                |(_, a, b)| Directive::Skip(a, b),
            ),
            map(
                tuple((
                    preceded(cc::space0, data_directive),
                    separated_list0(parse_comma, preceded(cc::space0, argument)),
                )),
                |(dir, a)| Directive::Data(dir, a),
            ),
            map(
                tuple((
                    preceded(cc::space0, bc::tag(".string")),
                    separated_list0(parse_comma, preceded(cc::space0, escaped_string)),
                )),
                |(_, a)| Directive::StringData(a),
            ),
            map(
                tuple((
                    preceded(cc::space0, bc::tag(".if")),
                    preceded(cc::space0, argument),
                )),
                |(_, a)| Directive::CondIf(a),
            ),
            map(preceded(cc::space0, bc::tag(".else")), |_| {
                Directive::CondElse
            }),
            map(preceded(cc::space0, bc::tag(".endif")), |_| {
                Directive::CondEndif
            }),
            map(
                tuple((
                    preceded(cc::space0, bc::tag(".include")),
                    preceded(cc::space0, escaped_string),
                )),
                |(_, a)| Directive::Include(a),
            ),
            map(
                tuple((
                    preceded(cc::space0, bc::tag(".error")),
                    preceded(cc::space0, escaped_string),
                )),
                |(_, a)| Directive::ErrorDir(a),
            ),
        )),
    )(input)
}

fn parse_statement(input: Span<'_>) -> VOIResult<'_, (Option<LabelDef>, Statement)> {
    context(
        "statement",
        terminated(
            alt((
                map(
                    pair(opt(parse_label_def), parse_variable_def),
                    |(l, stmt)| (l, Statement::VariableDef(stmt)),
                ),
                map(pair(opt(parse_label_def), parse_directive), |(l, stmt)| {
                    (l, Statement::Directive(stmt))
                }),
                map(
                    pair(opt(parse_label_def), parse_instruction),
                    |(l, stmt)| (l, Statement::Instr(stmt)),
                ),
                map(parse_label_def, |stmt| (None, Statement::LabelDef(stmt))),
            )),
            cut(alt((
                value((), pair(cc::space0, cc::line_ending)),
                value(
                    (),
                    // comment
                    tuple((
                        cc::space0,
                        cc::char('#'),
                        cc::not_line_ending,
                        cc::line_ending,
                    )),
                ),
            ))),
        ),
    )(input)
}

const INCLUDE_DEPTH: usize = 5;

fn parse_source_code<'a>(
    include_depth: usize,
    file_name: Rc<String>,
    input: &'a str,
) -> FinalVOIResult<'a, Vec<(Rc<String>, usize, Statement)>> {
    if include_depth == 0 {
        nom::Err::Error(SourceError::IncludeDepthTooBig);
    }
    let (s, out) = all_consuming(terminated(
        many0(preceded(
            empty_or_comment,
            pair(|input: Span<'a>| Ok((input, input.line())), parse_statement),
        )),
        empty_or_comment,
    ))(Span::<'a>::new(input, true))
    .map(|(s, list)| {
        let mut out = vec![];
        for (line_no, (label, stmt)) in list {
            if let Some(label) = label {
                out.push((file_name.clone(), line_no, Statement::LabelDef(label)));
            }
            out.push((file_name.clone(), line_no, stmt));
        }
        (s, out)
    })
    .map_err(|e| e.map(|e| SourceError::Nom(e)))?;
    let mut new_out = vec![];
    for (file, l, stmt) in out {
        match stmt {
            Statement::Directive(Directive::Include(include_path)) => {
                let new_input = fs::read_to_string(&include_path)
                    .map_err(|e| nom::Err::Error(SourceError::IO(include_path.clone(), e)))?;
                let sout =
                    parse_source_code(include_depth - 1, Rc::new(include_path.clone()), &new_input);
                match sout {
                    Ok((_, new_stmts)) => {
                        new_out.extend(new_stmts);
                    }
                    Err(e) => {
                        match e {
                            nom::Err::Error(e) | nom::Err::Failure(e) => match e {
                                SourceError::Nom(e) => {
                                    let e = VerboseError {
                                        errors: e
                                            .errors
                                            .into_iter()
                                            .map(|(i, k)| (*i.data(), k))
                                            .collect(),
                                    };
                                    return Err(nom::Err::Error(SourceError::Include(
                                        include_path.clone(),
                                        convert_error(new_input.as_str(), e),
                                    )));
                                }
                                SourceError::IO(f, e) => {
                                    return Err(nom::Err::Error(SourceError::IO(f, e)));
                                }
                                SourceError::Include(f, e) => {
                                    return Err(nom::Err::Error(SourceError::Include(f, e)));
                                }
                                SourceError::IncludeDepthTooBig => {
                                    return Err(nom::Err::Error(SourceError::IncludeDepthTooBig));
                                }
                            },
                            e => {
                                return Err(nom::Err::Error(SourceError::Include(
                                    include_path.clone(),
                                    e.to_string(),
                                )));
                            }
                        };
                    }
                }
            }
            _ => {
                new_out.push((file.clone(), l, stmt.clone()));
            }
        }
    }
    Ok((s, new_out))
}

#[derive(thiserror::Error, Debug)]
enum AssembleError {
    #[error("Bad bits: {0}")]
    BadBits(i128),
    #[error("Bits already defined")]
    BitsAlreadyDefined,
    #[error("Label {0} already defined")]
    DefinedLabel(String),
    #[error("Bad expression {0}: {1}")]
    BadExpression(String, String),
    #[error("Unresolved in expression {0}: {1:?}")]
    UnresolvedInExpression(String, Vec<String>),
    #[error("Variable resolvement to deep")]
    ResolvementTooDeep,
    #[error("First statement is not .bits")]
    FirstNotBits,
    #[error("Bad alignment: {0}")]
    BadAlign(i128),
    #[error("Bad offset: {0}")]
    BadOffset(i128),
    #[error("Bits too small: {0}")]
    BitsTooSmall(usize),
    #[error("Unresolved variables: {0:?}")]
    UnresolvedVars(Vec<String>),
    #[error("Too many passes")]
    TooManyPasses,
    #[error("Operand too long: {0}")]
    OperandTooLong(i128),
    #[error("Operand too long: {0}")]
    OperandTooLong2(String),
    #[error("Unclosed conditional")]
    UnclosedCond,
    #[error("No conditional before")]
    NoCondBefore,
    #[error("User error: {0}")]
    UserError(String),
}

#[derive(Debug)]
struct PosAssembleError {
    file: Rc<String>,
    line_no: usize,
    error: AssembleError,
}

impl AssembleError {
    fn to_pos(self, file: Rc<String>, line_no: usize) -> PosAssembleError {
        PosAssembleError {
            file,
            line_no,
            error: self,
        }
    }
}

impl std::error::Error for PosAssembleError {}

impl Display for PosAssembleError {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result<(), std::fmt::Error> {
        write!(f, "{}:{}: {}", self.file, self.line_no, self.error)
    }
}

fn extract_vars_from_expr(expr: &str) -> Vec<String> {
    let mut vars = vec![];
    let mut chars = expr.chars();
    while let Some(c) = chars.next() {
        if c.is_numeric() {
            while let Some(c) = chars.next() {
                if c != '_' && !c.is_alphanumeric() {
                    break;
                }
            }
        } else if c == '_' || c.is_alphabetic() {
            let mut id = c.to_string();
            while let Some(c) = chars.next() {
                if c == '_' || c.is_alphanumeric() {
                    id.push(c);
                } else {
                    break;
                }
            }
            vars.push(id.clone());
        }
    }
    vars.sort();
    vars.dedup();
    vars
}

// statement number, argument number, required length in 4-bit words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct HintOpSize(usize, u8, u8);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ExprDest {
    stmt_no: usize,
    arg_no: usize,
    count: usize,
    pc: i128,     // position for instruction
    arg_pc: i128, // position for argument
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChangePlace {
    Var,
    InstrImm,
    InstrImm2,
    InstrRel,
    Byte,
    Word,
    Dword,
    Qword,
    Oword,
    Mword,
}

fn get_expr_dest(
    statements: &[(Rc<String>, usize, Statement)],
    dest: ExprDest,
) -> (&str, ChangePlace) {
    match &statements[dest.stmt_no].2 {
        Statement::VariableDef(VariableDef(_, val)) => (&val, ChangePlace::Var),
        Statement::Directive(Directive::Data(t, v)) => match t {
            DataDirective::DataByte => (&v[dest.arg_no].0, ChangePlace::Byte),
            DataDirective::DataWord => (&v[dest.arg_no].0, ChangePlace::Word),
            DataDirective::DataDword => (&v[dest.arg_no].0, ChangePlace::Dword),
            DataDirective::DataQword => (&v[dest.arg_no].0, ChangePlace::Qword),
            DataDirective::DataOword => (&v[dest.arg_no].0, ChangePlace::Oword),
            DataDirective::DataMword => (&v[dest.arg_no].0, ChangePlace::Mword),
        },
        Statement::Instr(instr) => match instr {
            Instruction::MovIndInstr { a, b } => {
                if dest.arg_no == 0 {
                    (&a.0, ChangePlace::InstrImm)
                } else {
                    (&b.0, ChangePlace::InstrImm2)
                }
            }
            Instruction::MovImmInstr { a, b } => {
                // in MOV [imm],imm operands in reverse order!
                if dest.arg_no == 0 {
                    (&b.0, ChangePlace::InstrImm)
                } else {
                    (&a.0, ChangePlace::InstrImm2)
                }
            }
            Instruction::Abs2Instr { a, b, .. } => {
                if dest.arg_no == 0 {
                    (&a.0, ChangePlace::InstrImm)
                } else {
                    (&b.0, ChangePlace::InstrImm2)
                }
            }
            Instruction::AbsInstr { a, .. } => (&a.0, ChangePlace::InstrImm),
            Instruction::RelInstr { a, .. } => (&a.0, ChangePlace::InstrRel),
            Instruction::ImmInstr { a, .. } => (&a.0, ChangePlace::InstrImm),
            _ => {
                panic!("Unsupported!");
            }
        },
        _ => {
            panic!("Unsupported!");
        }
    }
}

fn apply_changes(
    bits: usize,
    code: &mut Vec<u8>,
    code_pos: i128,
    place: ChangePlace,
    value: i128,
    old_nibble_count: Option<u8>,
) -> Option<u8> {
    let cp = usize::try_from(code_pos >> 1).unwrap();
    match place {
        ChangePlace::Var => None,
        ChangePlace::InstrImm | ChangePlace::InstrImm2 | ChangePlace::InstrRel => {
            let old_nibble_count = old_nibble_count.unwrap_or(1);
            let value = if place != ChangePlace::InstrRel {
                value as u128
            } else {
                let value = value - (code_pos + i128::from(old_nibble_count));
                if value >= 0 {
                    (value << 1) as u128
                } else {
                    (((-value - 1) << 1) | 1) as u128
                }
            };
            let req_bits = 128 - value.leading_zeros();
            let nibble_count = std::cmp::max(u8::try_from((req_bits + 2) / 3).unwrap(), 1);
            for i in 0..old_nibble_count {
                let cur_pos = code_pos.checked_add(i as i128).unwrap();
                let cur_cp = usize::try_from(cur_pos >> 1).unwrap();
                let nibble_val = u8::try_from(
                    ((value >> 3 * i) & 7) | if i + 1 == old_nibble_count { 8 } else { 0 },
                )
                .unwrap();
                if (cur_pos & 1) != 0 {
                    code[cur_cp] = (code[cur_cp] & 15) | (nibble_val << 4);
                } else {
                    code[cur_cp] = (code[cur_cp] & 0xf0) | nibble_val;
                }
            }
            Some(std::cmp::max(nibble_count, old_nibble_count))
        }
        ChangePlace::Byte => {
            assert_eq!(0, code_pos & 1);
            code[cp] = u8::try_from(value & 0xff).unwrap();
            None
        }
        ChangePlace::Word => {
            assert_eq!(0, code_pos & 1);
            let bytes = u16::try_from(value & 0xffff).unwrap().to_le_bytes();
            code[cp] = bytes[0];
            code[cp + 1] = bytes[1];
            None
        }
        ChangePlace::Dword => {
            assert_eq!(0, code_pos & 1);
            let bytes = u32::try_from(value & ((1i128 << 32) - 1))
                .unwrap()
                .to_le_bytes();
            code[cp..cp + 4].copy_from_slice(&bytes);
            None
        }
        ChangePlace::Qword => {
            assert_eq!(0, code_pos & 1);
            let bytes = u64::try_from(value & ((1i128 << 64) - 1))
                .unwrap()
                .to_le_bytes();
            code[cp..cp + 8].copy_from_slice(&bytes);
            None
        }
        ChangePlace::Oword => {
            assert_eq!(0, code_pos & 1);
            let bytes = (value as u128).to_le_bytes();
            code[cp..cp + 16].copy_from_slice(&bytes);
            None
        }
        ChangePlace::Mword => {
            assert_eq!(0, code_pos & 1);
            let len = bits >> 3;
            let mask = if bits < 128 {
                (1u128 << bits) - 1
            } else {
                u128::MAX
            };
            let bytes = ((value as u128) & mask).to_le_bytes();
            if len <= 16 {
                code[cp..cp + len].copy_from_slice(&bytes[0..len]);
            } else {
                code[cp..cp + 16].copy_from_slice(&bytes[0..16]);
                code[cp + 16..cp + len].fill(if value < 0 { 0xff } else { 0 });
            }
            None
        }
    }
}

fn resolve_expr<'a>(
    stmt_no: usize,
    bits: usize,
    depth_count: usize,
    resolved: &String,
    value: i128,
    code: &mut Vec<u8>,
    statements: &[(Rc<String>, usize, Statement)],
    old_hints: &[HintOpSize],
    cur_hints: &mut Vec<HintOpSize>,
    var_map: &mut HashMap<String, (i128, bool)>,
    unresolved_map: &mut HashMap<usize, (ExprDest, HashMap<String, i128>)>,
    resolve_var_map: &mut HashMap<String, Vec<usize>>,
) -> Result<(), PosAssembleError> {
    let file = statements[stmt_no].0.clone();
    let line_no = statements[stmt_no].1;
    if depth_count == 0 {
        return Err(AssembleError::ResolvementTooDeep.to_pos(file.clone(), line_no));
    }
    if let Some(unresolved_ids) = resolve_var_map.remove(resolved) {
        for unres_id in unresolved_ids {
            let mut do_remove = false;
            if let Some((expr_dest, vmap)) = unresolved_map.get_mut(&unres_id) {
                expr_dest.count -= 1;
                if expr_dest.count == 0 {
                    // resolve
                    do_remove = true;
                }
                vmap.insert(resolved.clone(), value);
            }
            if do_remove {
                let (expr_dest, vmap) = unresolved_map.remove(&unres_id).unwrap();
                let mut expr_ctx = Context::<TypeSet128>::new_with_types();
                for (var, value) in vmap {
                    expr_ctx.add_variable(&var, value);
                }
                // always set PC after settng variables
                expr_ctx.add_variable::<i128>("__pc__", expr_dest.pc);
                let (expr, chp) = get_expr_dest(statements, expr_dest);
                let dest_file = statements[expr_dest.stmt_no].0.clone();
                let dest_line_no = statements[expr_dest.stmt_no].1;
                let new_res_val = expr_ctx.evaluate::<i128>(expr).map_err(|e| {
                    AssembleError::BadExpression(expr.to_string(), e.into_inner().to_string())
                        .to_pos(dest_file.clone(), dest_line_no)
                })?;
                let new_hint = apply_changes(bits, code, expr_dest.arg_pc, chp, new_res_val, {
                    let arg = u8::from(chp == ChangePlace::InstrImm2);
                    old_hints
                        .binary_search_by_key(&(expr_dest.stmt_no, arg), |x| (x.0, x.1))
                        .map(|x| old_hints[x].2)
                        .ok()
                });
                if let Some(new_hint) = new_hint {
                    cur_hints.push(HintOpSize(
                        expr_dest.stmt_no,
                        u8::from(chp == ChangePlace::InstrImm2),
                        new_hint,
                    ));
                }
                if chp == ChangePlace::Var {
                    // resolve new variables
                    resolve_expr(
                        expr_dest.stmt_no,
                        bits,
                        depth_count - 1,
                        match &statements[expr_dest.stmt_no].2 {
                            Statement::VariableDef(VariableDef(name, _)) => &name,
                            _ => {
                                panic!("Unexpected");
                            }
                        },
                        new_res_val,
                        code,
                        statements,
                        old_hints,
                        cur_hints,
                        var_map,
                        unresolved_map,
                        resolve_var_map,
                    )?;
                }
            }
        }
    }
    Ok(())
}

#[derive(thiserror::Error, Debug)]
enum ExprError {
    #[error("Unresolved resolved: {0:?} {1:?}")]
    UnresolvedResolved(Vec<String>, Vec<(String, i128)>),
    #[error("Bad expression {0}: {1}")]
    BadExpression(String, String),
}

// return value or unresolved variables
fn try_eval_expr(
    var_map: &HashMap<String, (i128, bool)>,
    expr_ctx: &mut Context<TypeSet128>,
    expr: &str,
) -> Result<i128, ExprError> {
    let vars = extract_vars_from_expr(expr);
    let mut unresolved = vec![];
    for var in &vars {
        if !var_map.contains_key(var.as_str()) {
            // println!("  ExUnr: {:?}", var);
            unresolved.push(var.clone());
        }
    }
    if !unresolved.is_empty() {
        let mut resolved = vec![];
        for var in &vars {
            if let Some(val) = var_map.get(var.as_str()) {
                resolved.push((var.clone(), val.0));
            }
        }
        return Err(ExprError::UnresolvedResolved(unresolved, resolved));
    }
    expr_ctx
        .evaluate::<i128>(expr)
        .map_err(|e| ExprError::BadExpression(expr.to_string(), e.into_inner().to_string()))
}

// return value or unresolved variables
fn try_eval_expr_wrapper(
    file: Rc<String>,
    line_no: usize,
    var_map: &HashMap<String, (i128, bool)>,
    expr_ctx: &mut Context<TypeSet128>,
    expr: &str,
) -> Result<i128, PosAssembleError> {
    try_eval_expr(var_map, expr_ctx, expr).map_err(|e| match e {
        ExprError::UnresolvedResolved(unres, _) => {
            AssembleError::UnresolvedInExpression(expr.to_string(), unres).to_pos(file, line_no)
        }
        ExprError::BadExpression(e1, e2) => {
            AssembleError::BadExpression(e1, e2).to_pos(file, line_no)
        }
    })
}

// return value or unresolved variables
fn try_eval_boolexpr(
    var_map: &HashMap<String, (i128, bool)>,
    expr_ctx: &mut Context<TypeSet128>,
    expr: &str,
) -> Result<bool, ExprError> {
    let vars = extract_vars_from_expr(expr);
    let mut unresolved = vec![];
    for var in &vars {
        if !var_map.contains_key(var.as_str()) {
            // println!("  ExUnr: {:?}", var);
            unresolved.push(var.clone());
        }
    }
    if !unresolved.is_empty() {
        let mut resolved = vec![];
        for var in &vars {
            if let Some(val) = var_map.get(var.as_str()) {
                resolved.push((var.clone(), val.0));
            }
        }
        return Err(ExprError::UnresolvedResolved(unresolved, resolved));
    }
    expr_ctx
        .evaluate::<bool>(expr)
        .map_err(|e| ExprError::BadExpression(expr.to_string(), e.into_inner().to_string()))
}

// return value or unresolved variables
fn try_eval_boolexpr_wrapper(
    file: Rc<String>,
    line_no: usize,
    var_map: &HashMap<String, (i128, bool)>,
    expr_ctx: &mut Context<TypeSet128>,
    expr: &str,
) -> Result<bool, PosAssembleError> {
    try_eval_boolexpr(var_map, expr_ctx, expr).map_err(|e| match e {
        ExprError::UnresolvedResolved(unres, _) => {
            AssembleError::UnresolvedInExpression(expr.to_string(), unres).to_pos(file, line_no)
        }
        ExprError::BadExpression(e1, e2) => {
            AssembleError::BadExpression(e1, e2).to_pos(file, line_no)
        }
    })
}

fn add_unresolved(
    unresolved_map: &mut HashMap<usize, (ExprDest, HashMap<String, i128>)>,
    resolve_var_map: &mut HashMap<String, Vec<usize>>,
    unres_id: &mut usize,
    si: usize,
    unresolved: Vec<String>,
    resolved: Vec<(String, i128)>,
    arg_no: usize,
    pc: i128,
    arg_pc: i128,
) {
    unresolved_map.insert(
        *unres_id,
        (
            ExprDest {
                stmt_no: si,
                count: unresolved.len(),
                arg_no,
                pc,
                arg_pc,
            },
            resolved.into_iter().collect::<HashMap<_, _>>(),
        ),
    );
    for unknown_var in unresolved {
        if let Some(list) = resolve_var_map.get_mut(&unknown_var) {
            list.push(*unres_id);
        } else {
            resolve_var_map.insert(unknown_var, vec![*unres_id]);
        }
    }
    *unres_id += 1;
}

#[inline]
fn push_nibble(code: &mut Vec<u8>, pc: &mut i128, nibble: u8) {
    if (*pc & 1) != 0 {
        let c = code.last_mut().unwrap();
        *c = (*c & 0x0f) | ((nibble & 0xf) << 4);
    } else {
        code.push(nibble & 0xf);
    }
    *pc += 1;
}

const RESOLVE_DEPTH: usize = 20;

// reserve nibbles for operand
fn reserve_operand(
    code: &mut Vec<u8>,
    hints: &[HintOpSize],
    pc: &mut i128,
    hint_count: &mut usize,
    stmt_no: usize,
    arg: u8,
) -> u8 {
    let res_nibbles = if *hint_count < hints.len() {
        if hints[*hint_count].0 == stmt_no {
            if hints[*hint_count].1 == arg {
                let ret = hints[*hint_count].2;
                *hint_count += 1;
                ret
            } else {
                1
            }
        } else {
            // skip all older hints
            while *hint_count < hints.len() && hints[*hint_count].0 < stmt_no {
                *hint_count += 1;
            }
            1
        }
    } else {
        1
    };
    for _ in 0..res_nibbles {
        push_nibble(code, pc, 0);
    }
    res_nibbles
}

fn pass_assemble(
    statements: &[(Rc<String>, usize, Statement)],
    hints: &[HintOpSize],
) -> Result<(Vec<u8>, Vec<HintOpSize>), PosAssembleError> {
    // value - (value, label) - if label true then label.
    let mut var_map = HashMap::<String, (i128, bool)>::new();
    // key - unresolved id, value - expression destination
    let mut unresolved_map = HashMap::<usize, (ExprDest, HashMap<String, i128>)>::new();
    // resolve var map: key - variable to resolve,
    // value - list of indices of unresolved expression
    let mut resolve_var_map = HashMap::<String, Vec<usize>>::new();
    var_map.insert("__pc__".to_string(), (0, true));
    let mut expr_ctx = Context::<TypeSet128>::new_with_types();
    expr_ctx.add_variable::<i128>("__pc__", 0);
    // count counts nibbles (4-bit words)
    let mut pc: i128 = 0;
    let mut unres_id = 0;
    let mut bits = 1usize; // must be set
    let mut new_hints = vec![];
    let mut code = vec![];
    let mut hint_count = 0;
    let mut max_nibble_count = 0;
    let mut bits_defined = false;
    // conditional stack (for if else endif)
    let mut cond_stack: Vec<bool> = vec![];
    let file = statements
        .get(0)
        .map(|(file, _, _)| file.clone())
        .unwrap_or(Rc::new(String::new()));
    // first pass
    for (si, (file, line_no, stmt)) in statements.into_iter().enumerate() {
        let line_no = *line_no;
        let do_stmt = cond_stack.last().copied().unwrap_or(true);
        expr_ctx.add_variable::<i128>("__pc__", pc);
        var_map.insert("__pc__".to_string(), (pc, true));
        match stmt {
            Statement::LabelDef(LabelDef(label)) => {
                if do_stmt {
                    if var_map.insert(label.clone(), (pc, true)).is_none() {
                        expr_ctx.add_variable(label, pc);
                        resolve_expr(
                            si,
                            bits,
                            RESOLVE_DEPTH,
                            label,
                            pc,
                            &mut code,
                            statements,
                            &hints,
                            &mut new_hints,
                            &mut var_map,
                            &mut unresolved_map,
                            &mut resolve_var_map,
                        )?;
                    } else {
                        return Err(AssembleError::DefinedLabel(label.to_string())
                            .to_pos(file.clone(), line_no));
                    }
                }
            }
            Statement::VariableDef(VariableDef(name, expr)) => {
                if do_stmt {
                    match try_eval_expr(&var_map, &mut expr_ctx, expr) {
                        Ok(value) => {
                            if let Some((_, label)) = var_map.get(name) {
                                if *label {
                                    return Err(AssembleError::DefinedLabel(name.to_string())
                                        .to_pos(file.clone(), line_no));
                                }
                            }
                            let old = var_map.insert(name.to_string(), (value, false));
                            expr_ctx.add_variable(name, value);
                            if old.is_none() {
                                resolve_expr(
                                    si,
                                    bits,
                                    RESOLVE_DEPTH,
                                    name,
                                    value,
                                    &mut code,
                                    statements,
                                    &hints,
                                    &mut new_hints,
                                    &mut var_map,
                                    &mut unresolved_map,
                                    &mut resolve_var_map,
                                )?;
                            }
                        }
                        Err(ExprError::UnresolvedResolved(unresolved, resolved)) => {
                            add_unresolved(
                                &mut unresolved_map,
                                &mut resolve_var_map,
                                &mut unres_id,
                                si,
                                unresolved,
                                resolved,
                                0,
                                pc,
                                pc,
                            );
                        }
                        Err(ExprError::BadExpression(e1, e2)) => {
                            return Err(
                                AssembleError::BadExpression(e1, e2).to_pos(file.clone(), line_no)
                            );
                        }
                    }
                }
            }
            Statement::Directive(dir) => match dir {
                Directive::Bits(expr) => {
                    if do_stmt {
                        if bits_defined {
                            return Err(
                                AssembleError::BitsAlreadyDefined.to_pos(file.clone(), line_no)
                            );
                        }
                        let value = try_eval_expr_wrapper(
                            file.clone(),
                            line_no,
                            &var_map,
                            &mut expr_ctx,
                            &expr.0,
                        )?;
                        if value.count_ones() != 1
                            || value < 4
                            || value > i128::try_from(usize::MAX).unwrap_or(i128::MAX)
                        {
                            return Err(AssembleError::BadBits(value).to_pos(file.clone(), line_no));
                        }
                        bits = usize::try_from(value).unwrap();
                        max_nibble_count = u8::try_from(std::cmp::min(bits / 3, 128 / 3)).unwrap();
                        bits_defined = true;
                    }
                }
                Directive::Align(align, fill) => {
                    if do_stmt {
                        if (pc & 1) != 0 {
                            pc += 1; // align to byte
                        }
                        let align = try_eval_expr_wrapper(
                            file.clone(),
                            line_no,
                            &var_map,
                            &mut expr_ctx,
                            &align.0,
                        )?;
                        let fill = fill
                            .as_ref()
                            .map(|x| {
                                try_eval_expr_wrapper(
                                    file.clone(),
                                    line_no,
                                    &var_map,
                                    &mut expr_ctx,
                                    &x.0,
                                )
                            })
                            .unwrap_or(Ok(0))?;
                        if align < 0 || align > i128::try_from(usize::MAX).unwrap_or(i128::MAX) {
                            return Err(
                                AssembleError::BadAlign(align).to_pos(file.clone(), line_no)
                            );
                        }
                        let fill = u8::try_from(fill & 0xff).unwrap();
                        let pc2 = pc >> 1;
                        let pc2_offset = pc2 % align;
                        if pc2_offset != 0 {
                            let len128 = align - pc2_offset;
                            let len = usize::try_from(len128).unwrap();
                            code.extend(vec![fill; len]);
                            pc += len128 << 1;
                        }
                    }
                }
                Directive::Skip(offset, fill) => {
                    if do_stmt {
                        if (pc & 1) != 0 {
                            pc += 1; // align to byte
                        }
                        let offset = try_eval_expr_wrapper(
                            file.clone(),
                            line_no,
                            &var_map,
                            &mut expr_ctx,
                            &offset.0,
                        )?;
                        let fill = fill
                            .as_ref()
                            .map(|x| {
                                try_eval_expr_wrapper(
                                    file.clone(),
                                    line_no,
                                    &var_map,
                                    &mut expr_ctx,
                                    &x.0,
                                )
                            })
                            .unwrap_or(Ok(0))?;
                        if offset < 0 || offset > i128::try_from(usize::MAX).unwrap_or(i128::MAX) {
                            return Err(
                                AssembleError::BadOffset(offset).to_pos(file.clone(), line_no)
                            );
                        }
                        let fill = u8::try_from(fill & 0xff).unwrap();
                        let offset_usize = usize::try_from(offset).unwrap();
                        code.extend(vec![fill; offset_usize]);
                        pc += offset << 1;
                    }
                }
                Directive::Data(dtype, data) => {
                    if do_stmt {
                        if (pc & 1) != 0 {
                            pc += 1; // align to byte
                        }
                        let entry_len = match dtype {
                            DataDirective::DataByte => 1,
                            DataDirective::DataWord => 2,
                            DataDirective::DataDword => 4,
                            DataDirective::DataQword => 8,
                            DataDirective::DataOword => 16,
                            DataDirective::DataMword => {
                                if bits < 8 {
                                    return Err(AssembleError::BitsTooSmall(bits)
                                        .to_pos(file.clone(), line_no));
                                }
                                bits >> 3
                            }
                        };
                        for (i, expr) in data.into_iter().enumerate() {
                            expr_ctx.add_variable::<i128>("__pc__", pc);
                            var_map.insert("__pc__".to_string(), (pc, true));
                            let expr = &expr.0;
                            match try_eval_expr(&var_map, &mut expr_ctx, expr) {
                                Ok(value) => {
                                    let mask = if entry_len < 16 {
                                        (1u128 << (entry_len * 8)) - 1
                                    } else {
                                        u128::MAX
                                    };
                                    let uvalue = (value as u128) & mask;
                                    match entry_len {
                                        1 => {
                                            code.push(u8::try_from(uvalue).unwrap());
                                        }
                                        2 => {
                                            code.extend(
                                                u16::try_from(uvalue).unwrap().to_le_bytes(),
                                            );
                                        }
                                        4 => {
                                            code.extend(
                                                u32::try_from(uvalue).unwrap().to_le_bytes(),
                                            );
                                        }
                                        8 => {
                                            code.extend(
                                                u64::try_from(uvalue).unwrap().to_le_bytes(),
                                            );
                                        }
                                        16 => {
                                            code.extend(uvalue.to_le_bytes());
                                        }
                                        _ => {
                                            code.extend(uvalue.to_le_bytes());
                                            let fill = if value < 0 { 0xff } else { 0 };
                                            code.extend(
                                                std::iter::repeat(fill).take(entry_len - 16),
                                            );
                                        }
                                    }
                                }
                                Err(ExprError::UnresolvedResolved(unresolved, resolved)) => {
                                    add_unresolved(
                                        &mut unresolved_map,
                                        &mut resolve_var_map,
                                        &mut unres_id,
                                        si,
                                        unresolved,
                                        resolved,
                                        i,
                                        pc,
                                        pc,
                                    );
                                    code.extend(std::iter::repeat(0).take(entry_len));
                                }
                                Err(ExprError::BadExpression(e1, e2)) => {
                                    return Err(AssembleError::BadExpression(e1, e2)
                                        .to_pos(file.clone(), line_no));
                                }
                            }
                            pc += i128::try_from(entry_len).unwrap() << 1;
                        }
                    }
                }
                Directive::StringData(data) => {
                    if do_stmt {
                        if (pc & 1) != 0 {
                            pc += 1; // align to byte
                        }
                        for single_string in data.into_iter() {
                            code.extend(single_string.as_bytes());
                        }
                    }
                }
                Directive::CondIf(cond) => {
                    let value = try_eval_boolexpr_wrapper(
                        file.clone(),
                        line_no,
                        &var_map,
                        &mut expr_ctx,
                        &cond.0,
                    )?;
                    cond_stack.push(value & do_stmt);
                }
                Directive::CondElse => {
                    let prev_cond = if cond_stack.len() >= 2 {
                        cond_stack[cond_stack.len() - 2]
                    } else {
                        true
                    };
                    if let Some(cond) = cond_stack.last_mut() {
                        if prev_cond {
                            *cond = !*cond;
                        }
                    } else {
                        return Err(AssembleError::NoCondBefore.to_pos(file.clone(), line_no));
                    }
                }
                Directive::CondEndif => {
                    if cond_stack.pop().is_none() {
                        return Err(AssembleError::NoCondBefore.to_pos(file.clone(), line_no));
                    }
                }
                Directive::ErrorDir(err_str) => {
                    if do_stmt {
                        return Err(AssembleError::UserError(err_str.to_string())
                            .to_pos(file.clone(), line_no));
                    }
                }
                Directive::Include(_) => {
                    panic!("Unexpected!");
                }
            },
            Statement::Instr(instr) => {
                if do_stmt {
                    let instr_pc = pc;
                    let (opcode, opcode_len, op1, op2, rel) = match instr {
                        Instruction::MovIndInstr { a, b } => (0, 1, Some(&a.0), Some(&b.0), false),
                        Instruction::Abs2Instr { mnem, a, b } => {
                            let opcode = match mnem {
                                Abs2Mnemonic::InstrXor => 1,
                                Abs2Mnemonic::InstrAdc => 2,
                                Abs2Mnemonic::InstrSbc => 3,
                                Abs2Mnemonic::InstrAnd => 4,
                                Abs2Mnemonic::InstrOr => 5,
                                Abs2Mnemonic::InstrMov => 6,
                            };
                            (opcode, 1, Some(&a.0), Some(&b.0), false)
                        }
                        Instruction::AbsInstr { mnem, a } => {
                            let (opcode, opcode_len) = match mnem {
                                AbsMnemonic::InstrPush => (8, 1),
                                AbsMnemonic::InstrJmp => (9, 1),
                                AbsMnemonic::InstrPop => (10, 1),
                                AbsMnemonic::InstrRor => (16, 2),
                                AbsMnemonic::InstrLdsp => (17, 2),
                                AbsMnemonic::InstrWlen => (18, 2),
                            };
                            (opcode, opcode_len, Some(&a.0), None, false)
                        }
                        Instruction::ImmInstr { mnem, a } => {
                            let (opcode, opcode_len) = match mnem {
                                ImmMnemonic::InstrPush => (11, 1),
                                ImmMnemonic::InstrCall => (14, 1),
                            };
                            (opcode, opcode_len, Some(&a.0), None, false)
                        }
                        Instruction::RelInstr { mnem, a } => {
                            let (opcode, opcode_len) = match mnem {
                                RelMnemonic::InstrBcc => (12, 1),
                                RelMnemonic::InstrBne => (13, 1),
                            };
                            (opcode, opcode_len, Some(&a.0), None, true)
                        }
                        Instruction::ImplInstr { mnem } => {
                            let (opcode, opcode_len) = match mnem {
                                ImplMnemonic::InstrRet => (19, 2),
                                ImplMnemonic::InstrClc => (20, 2),
                                ImplMnemonic::InstrSec => (21, 2),
                                ImplMnemonic::InstrStop => (22, 2),
                                ImplMnemonic::InstrStop2 => (23, 2),
                            };
                            (opcode, opcode_len, None, None, true)
                        }
                        Instruction::MovImmInstr { a, b } => {
                            (7, 1, Some(&b.0), Some(&a.0), false) // operands in reverse order
                        }
                    };
                    if opcode_len == 2 {
                        push_nibble(&mut code, &mut pc, 15);
                    }
                    push_nibble(&mut code, &mut pc, opcode & 15);
                    // push operands
                    // pc points to operand (argument), instr_pc to instruction
                    if let Some(op1) = op1 {
                        match try_eval_expr(&var_map, &mut expr_ctx, op1) {
                            Ok(value) => {
                                let (value, nibble_count) = if rel {
                                    // if relative address
                                    let mut nibble_count = 1;
                                    let rel_value = value - (pc + i128::from(nibble_count));
                                    let mut pc_value = if rel_value >= 0 {
                                        (rel_value << 1) as u128
                                    } else {
                                        (((-rel_value - 1) << 1) | 1) as u128
                                    };
                                    loop {
                                        // find smallest nibble count for operand
                                        let req_bits = 128 - pc_value.leading_zeros();
                                        let new_nibble_count = std::cmp::max(
                                            u8::try_from((req_bits + 2) / 3).unwrap(),
                                            1,
                                        );
                                        if new_nibble_count <= nibble_count {
                                            // if found
                                            break;
                                        }
                                        nibble_count = new_nibble_count;
                                        let rel_value = value - (pc + i128::from(nibble_count));
                                        pc_value = if rel_value >= 0 {
                                            (rel_value << 1) as u128
                                        } else {
                                            (((-rel_value - 1) << 1) | 1) as u128
                                        };
                                    }
                                    (pc_value as u128, nibble_count)
                                } else {
                                    let value = value as u128;
                                    let req_bits = 128 - value.leading_zeros();
                                    let nibble_count =
                                        std::cmp::max(u8::try_from((req_bits + 2) / 3).unwrap(), 1);
                                    (value, nibble_count)
                                };
                                if nibble_count > max_nibble_count {
                                    return Err(AssembleError::OperandTooLong(value as i128)
                                        .to_pos(file.clone(), line_no));
                                }
                                for i in 0..nibble_count {
                                    let nibble_val = u8::try_from(
                                        ((value >> 3 * i) & 7)
                                            | if i + 1 == nibble_count { 8 } else { 0 },
                                    )
                                    .unwrap();
                                    push_nibble(&mut code, &mut pc, nibble_val);
                                }
                            }
                            Err(ExprError::UnresolvedResolved(unresolved, resolved)) => {
                                add_unresolved(
                                    &mut unresolved_map,
                                    &mut resolve_var_map,
                                    &mut unres_id,
                                    si,
                                    unresolved,
                                    resolved,
                                    0,
                                    instr_pc,
                                    pc,
                                );
                                // reserve nibbles for operand
                                let res_nibbles = reserve_operand(
                                    &mut code,
                                    &hints,
                                    &mut pc,
                                    &mut hint_count,
                                    si,
                                    0,
                                );
                                if res_nibbles > max_nibble_count {
                                    return Err(AssembleError::OperandTooLong2(op1.clone())
                                        .to_pos(file.clone(), line_no));
                                }
                            }
                            Err(ExprError::BadExpression(e1, e2)) => {
                                return Err(AssembleError::BadExpression(e1, e2)
                                    .to_pos(file.clone(), line_no));
                            }
                        }
                    }
                    if let Some(op2) = op2 {
                        match try_eval_expr(&var_map, &mut expr_ctx, op2) {
                            Ok(value) => {
                                let value = value as u128;
                                let req_bits = 128 - value.leading_zeros();
                                let nibble_count =
                                    std::cmp::max(u8::try_from((req_bits + 2) / 3).unwrap(), 1);
                                if nibble_count > max_nibble_count {
                                    return Err(AssembleError::OperandTooLong(value as i128)
                                        .to_pos(file.clone(), line_no));
                                }
                                for i in 0..nibble_count {
                                    let nibble_val = u8::try_from(
                                        ((value >> 3 * i) & 7)
                                            | if i + 1 == nibble_count { 8 } else { 0 },
                                    )
                                    .unwrap();
                                    push_nibble(&mut code, &mut pc, nibble_val);
                                }
                            }
                            Err(ExprError::UnresolvedResolved(unresolved, resolved)) => {
                                add_unresolved(
                                    &mut unresolved_map,
                                    &mut resolve_var_map,
                                    &mut unres_id,
                                    si,
                                    unresolved,
                                    resolved,
                                    1,
                                    instr_pc,
                                    pc,
                                );
                                // reserve nibbles for operand
                                let res_nibbles = reserve_operand(
                                    &mut code,
                                    &hints,
                                    &mut pc,
                                    &mut hint_count,
                                    si,
                                    1,
                                );
                                if res_nibbles > max_nibble_count {
                                    return Err(AssembleError::OperandTooLong2(op2.clone())
                                        .to_pos(file.clone(), line_no));
                                }
                            }
                            Err(ExprError::BadExpression(e1, e2)) => {
                                return Err(AssembleError::BadExpression(e1, e2)
                                    .to_pos(file.clone(), line_no));
                            }
                        }
                    }
                }
            }
        }
    }
    if !cond_stack.is_empty() {
        return Err(AssembleError::UnclosedCond.to_pos(file.clone(), 0));
    }
    if !resolve_var_map.is_empty() {
        let mut unres = resolve_var_map.keys().cloned().collect::<Vec<_>>();
        unres.sort();
        return Err(AssembleError::UnresolvedVars(unres).to_pos(file.clone(), 0));
    }
    new_hints.sort();
    Ok((code, new_hints))
}

const PASS_NUM: usize = 100;

fn assemble(statements: &[(Rc<String>, usize, Statement)]) -> Result<Vec<u8>, PosAssembleError> {
    let file = statements
        .get(0)
        .map(|(file, _, _)| file.clone())
        .unwrap_or(Rc::new(String::new()));
    {
        let first_instr_dir = statements
            .iter()
            .find(|(_, _, stmt)| matches!(*stmt, Statement::Directive(_) | Statement::Instr(_)));
        if let Some((this_file, line_no, stmt)) = first_instr_dir {
            if !matches!(stmt, Statement::Directive(Directive::Bits(_))) {
                return Err(AssembleError::FirstNotBits.to_pos(this_file.clone(), *line_no));
            }
        }
    }
    let mut old_out: Option<Vec<u8>> = None;
    let mut old_hints = vec![];
    let mut pass = 0;
    loop {
        if pass >= PASS_NUM {
            return Err(AssembleError::TooManyPasses.to_pos(file.clone(), 0));
        }
        println!("Pass {}", pass);
        let (new_out, new_hints) = pass_assemble(statements, &old_hints)?;
        if let Some(old_out) = &old_out {
            if *old_out == new_out {
                // if final pass
                break;
            }
        }
        old_out = Some(new_out);
        old_hints = new_hints;
        pass += 1;
    }
    Ok(old_out.unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn escaped_string_wrapper(input: &str) -> VOIResult<'_, String> {
        escaped_string(Span::new(input, true))
    }

    #[test]
    fn test_escaped_string() {
        assert_eq!(
            "ala ma kota".to_string(),
            escaped_string_wrapper("\'ala ma kota\'").unwrap().1
        );
        assert_eq!(
            "ala ma kota\r\n".to_string(),
            escaped_string_wrapper("\'ala ma kota\\r\\n\'").unwrap().1
        );
        assert_eq!(
            "ala ma 'kota'\r\n".to_string(),
            escaped_string_wrapper("\'ala ma \\'kota\\'\\r\\n\'")
                .unwrap()
                .1
        );
    }

    fn parse_instruction_wrapper(input: &str) -> VOIResult<'_, Instruction> {
        parse_instruction(Span::new(input, true))
    }

    #[test]
    fn test_parse_instruction() {
        assert_eq!(
            Instruction::MovIndInstr {
                a: Operand("xx + b".to_string()),
                b: Operand("yy + c".to_string())
            },
            parse_instruction_wrapper("mov [[xx + b]], [[yy + c]]")
                .unwrap()
                .1,
        );
        assert_eq!(
            Instruction::MovIndInstr {
                a: Operand(" __pc__  + b".to_string()),
                b: Operand("yy + c".to_string())
            },
            parse_instruction_wrapper("mov [[$ + b]], [[yy + c]]")
                .unwrap()
                .1,
        );
        assert_eq!(
            Instruction::MovIndInstr {
                a: Operand("xx + b  ".to_string()),
                b: Operand("yy + c  ".to_string())
            },
            parse_instruction_wrapper("  mov   [[  xx + b  ]]  , [[  yy + c  ]]   ")
                .unwrap()
                .1,
        );
        assert_eq!(
            Instruction::Abs2Instr {
                mnem: Abs2Mnemonic::InstrXor,
                a: Operand("xx * b".to_string()),
                b: Operand("yy + c".to_string())
            },
            parse_instruction_wrapper("xor [xx * b], [yy + c]")
                .unwrap()
                .1,
        );
        assert_eq!(
            Instruction::Abs2Instr {
                mnem: Abs2Mnemonic::InstrXor,
                a: Operand("xx * b   ".to_string()),
                b: Operand("yy + c  ".to_string())
            },
            parse_instruction_wrapper("  xor   [   xx * b   ]   , [  yy + c  ]    ")
                .unwrap()
                .1,
        );
        assert_eq!(
            Instruction::Abs2Instr {
                mnem: Abs2Mnemonic::InstrAdc,
                a: Operand("xx * b".to_string()),
                b: Operand("yy + c".to_string())
            },
            parse_instruction_wrapper("adc [xx * b], [yy + c]")
                .unwrap()
                .1,
        );
        assert_eq!(
            Instruction::Abs2Instr {
                mnem: Abs2Mnemonic::InstrSbc,
                a: Operand("xx * b".to_string()),
                b: Operand("yy + c".to_string())
            },
            parse_instruction_wrapper("sbc [xx * b], [yy + c]")
                .unwrap()
                .1,
        );
        assert_eq!(
            Instruction::Abs2Instr {
                mnem: Abs2Mnemonic::InstrAnd,
                a: Operand("xx * b".to_string()),
                b: Operand("yy + c".to_string())
            },
            parse_instruction_wrapper("and [xx * b], [yy + c]")
                .unwrap()
                .1,
        );
        assert_eq!(
            Instruction::Abs2Instr {
                mnem: Abs2Mnemonic::InstrOr,
                a: Operand("xx * b".to_string()),
                b: Operand("yy + c".to_string())
            },
            parse_instruction_wrapper("or [xx * b], [yy + c]")
                .unwrap()
                .1,
        );
        assert_eq!(
            Instruction::Abs2Instr {
                mnem: Abs2Mnemonic::InstrMov,
                a: Operand("xx * b".to_string()),
                b: Operand("yy + c".to_string())
            },
            parse_instruction_wrapper("mov [xx * b], [yy + c]")
                .unwrap()
                .1,
        );
        assert_eq!(
            Instruction::MovImmInstr {
                a: Operand("xx * b".to_string()),
                b: Operand("yy + c".to_string())
            },
            parse_instruction_wrapper("mov [xx * b], yy + c").unwrap().1,
        );
        assert_eq!(
            Instruction::MovImmInstr {
                a: Operand("xx * b".to_string()),
                b: Operand("yy + c   ".to_string())
            },
            parse_instruction_wrapper("   mov[xx * b],yy + c   ")
                .unwrap()
                .1,
        );
        assert_eq!(
            Instruction::RelInstr {
                mnem: RelMnemonic::InstrBcc,
                a: Operand("ddc".to_string()),
            },
            parse_instruction_wrapper("bcc ddc").unwrap().1,
        );
        assert_eq!(
            Instruction::RelInstr {
                mnem: RelMnemonic::InstrBcc,
                a: Operand("ddc   ".to_string()),
            },
            parse_instruction_wrapper("   bcc   ddc   ").unwrap().1,
        );
        assert_eq!(
            Instruction::RelInstr {
                mnem: RelMnemonic::InstrBne,
                a: Operand("ddc".to_string()),
            },
            parse_instruction_wrapper("bne ddc").unwrap().1,
        );
        assert_eq!(
            Instruction::AbsInstr {
                mnem: AbsMnemonic::InstrPush,
                a: Operand("af/df".to_string()),
            },
            parse_instruction_wrapper("push [af/df]").unwrap().1,
        );
        assert_eq!(
            Instruction::AbsInstr {
                mnem: AbsMnemonic::InstrPush,
                a: Operand("af/df".to_string()),
            },
            parse_instruction_wrapper("   push[af/df]   ").unwrap().1,
        );
        assert_eq!(
            Instruction::AbsInstr {
                mnem: AbsMnemonic::InstrJmp,
                a: Operand("af/df".to_string()),
            },
            parse_instruction_wrapper("jmp [af/df]").unwrap().1,
        );
        assert_eq!(
            Instruction::AbsInstr {
                mnem: AbsMnemonic::InstrPop,
                a: Operand("af/df".to_string()),
            },
            parse_instruction_wrapper("pop [af/df]").unwrap().1,
        );
        assert_eq!(
            Instruction::AbsInstr {
                mnem: AbsMnemonic::InstrRor,
                a: Operand("af/df".to_string()),
            },
            parse_instruction_wrapper("ror [af/df]").unwrap().1,
        );
        assert_eq!(
            Instruction::AbsInstr {
                mnem: AbsMnemonic::InstrLdsp,
                a: Operand("af/df".to_string()),
            },
            parse_instruction_wrapper("ldsp [af/df]").unwrap().1,
        );
        assert_eq!(
            Instruction::AbsInstr {
                mnem: AbsMnemonic::InstrWlen,
                a: Operand("af/df".to_string()),
            },
            parse_instruction_wrapper("wlen [af/df]").unwrap().1,
        );
        assert_eq!(
            Instruction::ImmInstr {
                mnem: ImmMnemonic::InstrPush,
                a: Operand("fgfgf".to_string()),
            },
            parse_instruction_wrapper("push fgfgf").unwrap().1,
        );
        assert_eq!(
            Instruction::ImmInstr {
                mnem: ImmMnemonic::InstrPush,
                a: Operand("fgfgf    ".to_string()),
            },
            parse_instruction_wrapper("  push   fgfgf    ").unwrap().1,
        );
        assert_eq!(
            Instruction::ImmInstr {
                mnem: ImmMnemonic::InstrCall,
                a: Operand("fgfgf".to_string()),
            },
            parse_instruction_wrapper("call fgfgf").unwrap().1,
        );
        assert_eq!(
            Instruction::ImplInstr {
                mnem: ImplMnemonic::InstrRet
            },
            parse_instruction_wrapper("ret").unwrap().1,
        );
        assert_eq!(
            Instruction::ImplInstr {
                mnem: ImplMnemonic::InstrRet
            },
            parse_instruction_wrapper("   ret    ").unwrap().1,
        );
        assert_eq!(
            Instruction::ImplInstr {
                mnem: ImplMnemonic::InstrClc
            },
            parse_instruction_wrapper("clc").unwrap().1,
        );
        assert_eq!(
            Instruction::ImplInstr {
                mnem: ImplMnemonic::InstrSec
            },
            parse_instruction_wrapper("sec").unwrap().1,
        );
        assert_eq!(
            Instruction::ImplInstr {
                mnem: ImplMnemonic::InstrStop
            },
            parse_instruction_wrapper("stop").unwrap().1,
        );
        assert_eq!(
            Instruction::ImplInstr {
                mnem: ImplMnemonic::InstrStop2
            },
            parse_instruction_wrapper("stop2").unwrap().1,
        );
    }

    fn parse_directive_wrapper(input: &str) -> VOIResult<'_, Directive> {
        parse_directive(Span::new(input, true))
    }

    #[test]
    fn test_parse_directive() {
        assert_eq!(
            Directive::Bits(Argument("x+b*c".to_string())),
            parse_directive_wrapper(".bits x+b*c").unwrap().1,
        );
        assert_eq!(
            Directive::Bits(Argument("x+b*c   ".to_string())),
            parse_directive_wrapper("  .bits   x+b*c   ").unwrap().1,
        );
        assert_eq!(
            Directive::Align(Argument("x+b*c".to_string()), None),
            parse_directive_wrapper(".align x+b*c").unwrap().1,
        );
        assert_eq!(
            Directive::Align(Argument("x+b*c   ".to_string()), None),
            parse_directive_wrapper("   .align   x+b*c   ").unwrap().1,
        );
        assert_eq!(
            Directive::Align(
                Argument("x+b*c".to_string()),
                Some(Argument("d+y".to_string()))
            ),
            parse_directive_wrapper(".align x+b*c, d+y").unwrap().1,
        );
        assert_eq!(
            Directive::Skip(Argument("x+b*c".to_string()), None),
            parse_directive_wrapper(".skip x+b*c").unwrap().1,
        );
        assert_eq!(
            Directive::Skip(Argument("x+b*c   ".to_string()), None),
            parse_directive_wrapper("  .skip   x+b*c   ").unwrap().1,
        );
        assert_eq!(
            Directive::Skip(
                Argument("x+b*c".to_string()),
                Some(Argument("d+y".to_string()))
            ),
            parse_directive_wrapper(".skip x+b*c, d+y").unwrap().1,
        );
        assert_eq!(
            Directive::Skip(
                Argument("x+b*c  ".to_string()),
                Some(Argument("d+y  ".to_string()))
            ),
            parse_directive_wrapper("  .skip   x+b*c  ,   d+y  ")
                .unwrap()
                .1,
        );
        assert_eq!(
            Directive::Skip(Argument("x+b*c".to_string()), None),
            parse_directive_wrapper(".space x+b*c").unwrap().1,
        );
        assert_eq!(
            Directive::Data(DataDirective::DataByte, vec![]),
            parse_directive_wrapper(".byte").unwrap().1,
        );
        assert_eq!(
            Directive::Data(DataDirective::DataByte, vec![Argument("x+b*c".to_string())]),
            parse_directive_wrapper(".byte x+b*c").unwrap().1,
        );
        assert_eq!(
            Directive::Data(
                DataDirective::DataByte,
                vec![
                    Argument("a".to_string()),
                    Argument("b".to_string()),
                    Argument("c".to_string()),
                ]
            ),
            parse_directive_wrapper(".byte a,b,c").unwrap().1,
        );
        assert_eq!(
            Directive::Data(
                DataDirective::DataByte,
                vec![
                    Argument("a  ".to_string()),
                    Argument("b  ".to_string()),
                    Argument("c  ".to_string()),
                ]
            ),
            parse_directive_wrapper("   .byte   a  ,  b  ,   c  ")
                .unwrap()
                .1,
        );
        assert_eq!(
            Directive::Data(
                DataDirective::DataWord,
                vec![
                    Argument("a".to_string()),
                    Argument("b".to_string()),
                    Argument("c".to_string()),
                ]
            ),
            parse_directive_wrapper(".word a,b,c").unwrap().1,
        );
        assert_eq!(
            Directive::Data(
                DataDirective::DataDword,
                vec![
                    Argument("a".to_string()),
                    Argument("b".to_string()),
                    Argument("c".to_string()),
                ]
            ),
            parse_directive_wrapper(".dword a,b,c").unwrap().1,
        );
        assert_eq!(
            Directive::Data(
                DataDirective::DataQword,
                vec![
                    Argument("a".to_string()),
                    Argument("b".to_string()),
                    Argument("c".to_string()),
                ]
            ),
            parse_directive_wrapper(".qword a,b,c").unwrap().1,
        );
        assert_eq!(
            Directive::Data(
                DataDirective::DataOword,
                vec![
                    Argument("a".to_string()),
                    Argument("b".to_string()),
                    Argument("c".to_string()),
                ]
            ),
            parse_directive_wrapper(".oword a,b,c").unwrap().1,
        );
        assert_eq!(
            Directive::Data(
                DataDirective::DataMword,
                vec![
                    Argument("a".to_string()),
                    Argument("b".to_string()),
                    Argument("c".to_string()),
                ]
            ),
            parse_directive_wrapper(".mword a,b,c").unwrap().1,
        );
        assert_eq!(
            Directive::Data(
                DataDirective::DataByte,
                vec![
                    Argument("a".to_string()),
                    Argument("b".to_string()),
                    Argument("c".to_string()),
                ]
            ),
            parse_directive_wrapper(".int8 a,b,c").unwrap().1,
        );
        assert_eq!(
            Directive::Data(
                DataDirective::DataWord,
                vec![
                    Argument("a".to_string()),
                    Argument("b".to_string()),
                    Argument("c".to_string()),
                ]
            ),
            parse_directive_wrapper(".int16 a,b,c").unwrap().1,
        );
        assert_eq!(
            Directive::Data(
                DataDirective::DataDword,
                vec![
                    Argument("a".to_string()),
                    Argument("b".to_string()),
                    Argument("c".to_string()),
                ]
            ),
            parse_directive_wrapper(".int32 a,b,c").unwrap().1,
        );
        assert_eq!(
            Directive::Data(
                DataDirective::DataQword,
                vec![
                    Argument("a".to_string()),
                    Argument("b".to_string()),
                    Argument("c".to_string()),
                ]
            ),
            parse_directive_wrapper(".int64 a,b,c").unwrap().1,
        );
        assert_eq!(
            Directive::Data(
                DataDirective::DataOword,
                vec![
                    Argument("a".to_string()),
                    Argument("b".to_string()),
                    Argument("c".to_string()),
                ]
            ),
            parse_directive_wrapper(".int128 a,b,c").unwrap().1,
        );
        assert_eq!(
            Directive::Data(
                DataDirective::DataMword,
                vec![
                    Argument("a".to_string()),
                    Argument("b".to_string()),
                    Argument("c".to_string()),
                ]
            ),
            parse_directive_wrapper(".mint a,b,c").unwrap().1,
        );
        assert_eq!(
            Directive::StringData(vec![
                "ala".to_string(),
                "bxx".to_string(),
                "wow".to_string(),
            ]),
            parse_directive_wrapper(r##".string 'ala', 'bxx', 'wow'"##)
                .unwrap()
                .1,
        );
        assert_eq!(
            Directive::CondIf(Argument("x+b*c".to_string())),
            parse_directive_wrapper(".if x+b*c").unwrap().1,
        );
        assert_eq!(
            Directive::CondElse,
            parse_directive_wrapper(".else").unwrap().1,
        );
        assert_eq!(
            Directive::CondEndif,
            parse_directive_wrapper(".endif").unwrap().1,
        );
        assert_eq!(
            Directive::Include("blabla.asm".to_string()),
            parse_directive_wrapper(".include 'blabla.asm'").unwrap().1,
        );
    }

    fn parse_statement_wrapper(input: &str) -> VOIResult<'_, (Option<LabelDef>, Statement)> {
        parse_statement(Span::new(input, true))
    }

    #[test]
    fn test_parse_statement() {
        assert_eq!(
            (
                None,
                Statement::Instr(Instruction::MovIndInstr {
                    a: Operand("xx + b".to_string()),
                    b: Operand("yy + c".to_string())
                })
            ),
            parse_statement_wrapper("mov [[xx + b]], [[yy + c]]\n")
                .unwrap()
                .1,
        );
        assert_eq!(
            (
                None,
                Statement::Instr(Instruction::RelInstr {
                    mnem: RelMnemonic::InstrBcc,
                    a: Operand("ddc   ".to_string()),
                })
            ),
            parse_statement_wrapper("   bcc   ddc   \n").unwrap().1,
        );
        assert_eq!(
            (
                Some(LabelDef("xxxy".to_string())),
                Statement::Instr(Instruction::RelInstr {
                    mnem: RelMnemonic::InstrBcc,
                    a: Operand("ddc   ".to_string()),
                })
            ),
            parse_statement_wrapper(" xxxy:  bcc   ddc   \n").unwrap().1,
        );
        assert_eq!(
            (
                None,
                Statement::Instr(Instruction::RelInstr {
                    mnem: RelMnemonic::InstrBcc,
                    a: Operand("ddc  ".to_string()),
                })
            ),
            parse_statement_wrapper("   bcc   ddc  # alala DDD \n")
                .unwrap()
                .1,
        );
        assert_eq!(
            (None, Statement::LabelDef(LabelDef("llcc".to_string()))),
            parse_statement_wrapper("   llcc:   \n").unwrap().1,
        );
        assert_eq!(
            (None, Statement::LabelDef(LabelDef("llcc".to_string()))),
            parse_statement_wrapper("   llcc:# dki5!!!  \n").unwrap().1,
        );
        assert_eq!(
            (
                None,
                Statement::VariableDef(VariableDef("lol".to_string(), "z*5  - 7   ".to_string()))
            ),
            parse_statement_wrapper("   lol = z*5 - 7   \n").unwrap().1,
        );
        assert_eq!(
            (
                Some(LabelDef("ldx".to_string())),
                Statement::VariableDef(VariableDef("lol".to_string(), "z*5  - 7   ".to_string()))
            ),
            parse_statement_wrapper(" ldx:  lol = z*5 - 7   \n")
                .unwrap()
                .1,
        );
        assert_eq!(
            (
                None,
                Statement::VariableDef(VariableDef("lol".to_string(), "z*5  - 7".to_string()))
            ),
            parse_statement_wrapper("lol=z*5 - 7\n").unwrap().1,
        );
        assert_eq!(
            (
                None,
                Statement::Directive(Directive::Data(
                    DataDirective::DataDword,
                    vec![
                        Argument("a".to_string()),
                        Argument("b".to_string()),
                        Argument("c".to_string()),
                    ]
                ))
            ),
            parse_statement_wrapper(".int32 a,b,c\n").unwrap().1,
        );
        assert_eq!(
            (
                Some(LabelDef("data".to_string())),
                Statement::Directive(Directive::Data(
                    DataDirective::DataDword,
                    vec![
                        Argument("a".to_string()),
                        Argument("b".to_string()),
                        Argument("c".to_string()),
                    ]
                ))
            ),
            parse_statement_wrapper("data: .int32 a,b,c\n").unwrap().1,
        );
        assert_eq!(
            (
                None,
                Statement::Directive(Directive::Data(
                    DataDirective::DataDword,
                    vec![
                        Argument("a".to_string()),
                        Argument("b".to_string()),
                        Argument("c  ".to_string()),
                    ]
                ))
            ),
            parse_statement_wrapper(".int32 a,b,c  # xkdd03011#r^\n")
                .unwrap()
                .1,
        );
    }

    struct FileWrite(String);

    impl FileWrite {
        fn new(path: &str, content: &str) -> Self {
            fs::write(path, content).unwrap();
            FileWrite(path.to_string())
        }
    }

    impl FileWrite {
        fn use_it(&self) {}
    }

    impl Drop for FileWrite {
        fn drop(&mut self) {
            fs::remove_file(&self.0).unwrap();
        }
    }

    #[test]
    fn test_parse_source_code() {
        let filename = Rc::new("main".to_string());
        assert_eq!(
            vec![
                (
                    filename.clone(),
                    1,
                    Statement::Directive(Directive::Bits(Argument("8".to_string())))
                ),
                (
                    filename.clone(),
                    2,
                    Statement::LabelDef(LabelDef("start".to_string()))
                ),
                (
                    filename.clone(),
                    5,
                    Statement::Instr(Instruction::ImplInstr {
                        mnem: ImplMnemonic::InstrClc
                    })
                ),
                (
                    filename.clone(),
                    6,
                    Statement::LabelDef(LabelDef("some".to_string()))
                ),
                (
                    filename.clone(),
                    6,
                    Statement::Instr(Instruction::ImplInstr {
                        mnem: ImplMnemonic::InstrSec
                    })
                ),
                (
                    filename.clone(),
                    7,
                    Statement::LabelDef(LabelDef("lol".to_string()))
                ),
                (
                    filename.clone(),
                    7,
                    Statement::VariableDef(VariableDef("x".to_string(), "6     ".to_string()))
                ),
                (
                    filename.clone(),
                    8,
                    Statement::LabelDef(LabelDef("hehe".to_string()))
                ),
                (
                    filename.clone(),
                    8,
                    Statement::Directive(Directive::Data(
                        DataDirective::DataDword,
                        vec![Argument("331".to_string())]
                    ))
                ),
            ],
            parse_source_code(
                INCLUDE_DEPTH,
                filename.clone(),
                r##".bits 8
start:
# xxxx
# yyyyy
            clc
some:       sec     # next
lol:        x=6     # some other
hehe:       .dword 331
# xxx
# wow
"##
            )
            .unwrap()
            .1
        );
        {
            let fw = FileWrite::new(
                "blablaxxx2144.inc",
                r##".byte 1
.byte 2
"##,
            );
            assert_eq!(
                Err(concat!(
                    "Parsing Error: IO(\"blabla213311.inc\", ",
                    "Os { code: 2, kind: NotFound, message: ",
                    "\"No such file or directory\" })"
                )
                .to_string()),
                parse_source_code(
                    INCLUDE_DEPTH,
                    filename,
                    r##".bits 16
                .include 'blabla213311.inc'
                .byte 61
"##
                )
                .map_err(|e| e.to_string())
            );
            fw.use_it();
        }
    }

    fn to_string_helper<T: ToString, It: IntoIterator<Item = T>>(v: It) -> Vec<String> {
        v.into_iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn test_extract_vars_from_expr() {
        assert_eq!(Vec::<String>::new(), extract_vars_from_expr("1 + 7"));
        assert_eq!(Vec::<String>::new(), extract_vars_from_expr("1+7"));
        assert_eq!(
            to_string_helper(["a", "b", "c"]),
            extract_vars_from_expr("a*b+c")
        );
        assert_eq!(
            to_string_helper(["ax", "b", "czz"]),
            extract_vars_from_expr(" ax  *  b  / czz  ")
        );
        assert_eq!(
            to_string_helper(["_b", "ax", "czz"]),
            extract_vars_from_expr(" ax  *  0x11 * _b  / czz  ")
        );
        assert_eq!(
            to_string_helper(["_b", "ax", "czz"]),
            extract_vars_from_expr(" ax  *  $0x11 * $_b  / czz  ")
        );
        assert_eq!(
            to_string_helper(["_0b", "aXx", "cz1z"]),
            extract_vars_from_expr(" aXx  *  $0x11 * $_0b  / cz1z  ")
        );
        assert_eq!(
            to_string_helper(["ax", "b", "czz"]),
            extract_vars_from_expr(" ax  *  b  / czz + ax  ")
        );
        assert_eq!(
            to_string_helper(["__pc__"]),
            extract_vars_from_expr("__pc__-2")
        );
    }

    fn apply_changes_helper(
        bits: usize,
        mut code: Vec<u8>,
        code_pos: i128,
        place: ChangePlace,
        value: i128,
        old_nibble_count: Option<u8>,
    ) -> (Vec<u8>, Option<u8>) {
        let p = apply_changes(bits, &mut code, code_pos, place, value, old_nibble_count);
        (code, p)
    }

    #[test]
    fn test_apply_changes() {
        assert_eq!(
            (vec![0, 0, 212, 0, 0], None),
            apply_changes_helper(16, vec![0, 0, 0, 0, 0], 4, ChangePlace::Byte, -44, None)
        );
        assert_eq!(
            (vec![0, 0, 229, 17, 0], None),
            apply_changes_helper(16, vec![0, 0, 0, 0, 0], 4, ChangePlace::Word, 4581, None)
        );
        assert_eq!(
            (vec![0, 0, 0xd7, 0xf8, 0], None),
            apply_changes_helper(
                16,
                vec![0, 0, 229, 17, 0],
                4,
                ChangePlace::Word,
                -1833,
                None
            )
        );
        assert_eq!(
            (vec![0, 0, 0, 0xca, 0xdb, 0xfa, 0, 0], None),
            apply_changes_helper(16, vec![0; 8], 6, ChangePlace::Dword, 0xfadbca, None)
        );
        assert_eq!(
            (
                vec![
                    0, 0, 0, 0, 0, 0xcc, 0x23, 0xca, 0xdb, 0x75, 0x09, 0x12, 0xe2, 0, 0, 0
                ],
                None
            ),
            apply_changes_helper(
                16,
                vec![0; 16],
                10,
                ChangePlace::Qword,
                0xe2120975dbca23cc,
                None
            )
        );
        assert_eq!(
            (
                vec![
                    0, 0, 0, 0, 0, 0x77, 0x66, 0x45, 0x45, 0x23, 0x01, 0xa1, 0xcc, 0xcc, 0x23,
                    0xca, 0xdb, 0x75, 0x09, 0x12, 0xe2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                ],
                None
            ),
            apply_changes_helper(
                16,
                vec![0; 32],
                10,
                ChangePlace::Oword,
                0xe2120975dbca23cc_cca1012345456677u128 as i128,
                None
            )
        );
        assert_eq!(
            (
                vec![
                    0, 0, 0, 0, 0, 0x77, 0x66, 0x45, 0x45, 0x23, 0x01, 0xa1, 0xcc, 0xcc, 0x23,
                    0xca, 0xdb, 0x75, 0x09, 0x12, 0xe2, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
                    0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0,
                    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
                ],
                None
            ),
            apply_changes_helper(
                256,
                vec![0; 64],
                10,
                ChangePlace::Mword,
                0xe2120975dbca23cc_cca1012345456677u128 as i128,
                None
            )
        );
        assert_eq!(
            (
                vec![
                    0, 0, 0, 0, 0, 0x77, 0x66, 0x45, 0x45, 0x23, 0x01, 0xa1, 0xcc, 0xcc, 0x23,
                    0xca, 0xdb, 0x75, 0x09, 0x12, 0x72, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                    0, 0, 0
                ],
                None
            ),
            apply_changes_helper(
                256,
                vec![0; 64],
                10,
                ChangePlace::Mword,
                0x72120975dbca23cc_cca1012345456677u128 as i128,
                None
            )
        );
        assert_eq!(
            (vec![0, 0, 0, 0xca, 0xdb, 0, 0, 0], None),
            apply_changes_helper(16, vec![0; 8], 6, ChangePlace::Mword, 0xdbca, None)
        );
        assert_eq!(
            (vec![0, 0, 11, 0, 0], Some(1)),
            apply_changes_helper(16, vec![0, 0, 0, 0, 0], 4, ChangePlace::InstrImm, 3, None)
        );
        assert_eq!(
            (vec![0, 0, 11, 0, 0], Some(1)),
            apply_changes_helper(16, vec![0, 0, 0, 0, 0], 4, ChangePlace::InstrImm2, 3, None)
        );
        assert_eq!(
            (vec![0, 0, 0x2b, 0, 0], Some(1)),
            apply_changes_helper(
                16,
                vec![0, 0, 0x23, 0, 0],
                4,
                ChangePlace::InstrImm,
                3,
                None
            )
        );
        assert_eq!(
            (vec![0, 0, 0xb0, 0, 0], Some(1)),
            apply_changes_helper(16, vec![0, 0, 0, 0, 0], 5, ChangePlace::InstrImm, 3, None)
        );
        assert_eq!(
            (vec![0, 0, 0xb3, 0, 0], Some(1)),
            apply_changes_helper(
                16,
                vec![0, 0, 0x23, 0, 0],
                5,
                ChangePlace::InstrImm,
                3,
                None
            )
        );
        // force greatest length
        assert_eq!(
            (vec![0, 0, 0x83, 0, 0], Some(2)),
            apply_changes_helper(
                16,
                vec![0, 0, 0, 0, 0],
                4,
                ChangePlace::InstrImm,
                3,
                Some(2)
            )
        );
        assert_eq!(
            (vec![0, 0, 0xd0, 0, 0], Some(2)),
            apply_changes_helper(16, vec![0, 0, 0, 0, 0], 5, ChangePlace::InstrImm, 53, None)
        );
        assert_eq!(
            (vec![0, 0, 0x50, 0xe, 0], Some(2)),
            apply_changes_helper(
                16,
                vec![0, 0, 0, 0, 0],
                5,
                ChangePlace::InstrImm,
                53,
                Some(2)
            )
        );
        assert_eq!(
            (vec![0, 0, 0x00, 0x1, 0x47, 0xb, 0], Some(5)),
            apply_changes_helper(
                32,
                vec![0, 0, 0, 0, 0, 0, 0],
                6,
                ChangePlace::InstrImm,
                0o34701,
                Some(5)
            )
        );
        assert_eq!(
            (vec![0, 0, 0xd8, 0, 0], Some(1)),
            apply_changes_helper(
                16,
                vec![0, 0, 0xdd, 0, 0],
                4,
                ChangePlace::InstrImm,
                0,
                None
            )
        );
        assert_eq!(
            (vec![0, 0, 0x80, 0, 0], Some(1)),
            apply_changes_helper(16, vec![0, 0, 0, 0, 0], 5, ChangePlace::InstrRel, 6, None)
        );
        assert_eq!(
            (vec![0, 0, 0xe0, 0, 0], Some(1)),
            apply_changes_helper(16, vec![0, 0, 0, 0, 0], 5, ChangePlace::InstrRel, 9, None)
        );
        assert_eq!(
            (vec![0, 0, 0x90, 0, 0], Some(1)),
            apply_changes_helper(16, vec![0, 0, 0, 0, 0], 5, ChangePlace::InstrRel, 5, None)
        );
        assert_eq!(
            (vec![0, 0, 0xb0, 0, 0], Some(1)),
            apply_changes_helper(16, vec![0, 0, 0, 0, 0], 5, ChangePlace::InstrRel, 4, None)
        );
        assert_eq!(
            (vec![0, 0, 0, 10, 0], Some(2)),
            apply_changes_helper(
                16,
                vec![0, 0, 0, 0, 0],
                5,
                ChangePlace::InstrRel,
                15,
                Some(2)
            )
        );
        assert_eq!(
            (vec![0, 0, 0x20, 10, 0], Some(2)),
            apply_changes_helper(
                16,
                vec![0, 0, 0, 0, 0],
                5,
                ChangePlace::InstrRel,
                16,
                Some(2)
            )
        );
        assert_eq!(
            (vec![0, 0, 0xa2, 0, 0], Some(2)),
            apply_changes_helper(
                16,
                vec![0, 0, 0, 0, 0],
                4,
                ChangePlace::InstrRel,
                15,
                Some(2)
            )
        );
        assert_eq!(
            (vec![0, 0, 0x93, 0, 0], Some(2)),
            apply_changes_helper(
                16,
                vec![0, 0, 0, 0, 0],
                4,
                ChangePlace::InstrRel,
                0,
                Some(2)
            )
        );
    }

    fn assemble_helper(input: &str) -> Result<Vec<u8>, String> {
        let statements = parse_source_code(INCLUDE_DEPTH, Rc::new("main".to_string()), input)
            .unwrap()
            .1;
        assemble(&statements).map_err(|e| e.to_string())
    }

    #[test]
    fn test_assemble() {
        assert_eq!(
            Ok(vec![0x6f]),
            assemble_helper(
                r##".bits 16
stop
"##
            )
        );
        assert_eq!(
            Ok(vec![0x6f]),
            assemble_helper(
                r##".bits 16
start:   stop
"##
            )
        );
        assert_eq!(
            Ok(vec![0xb0, 0xe]),
            assemble_helper(
                r##".bits 16
        mov [[3]], [[6]]
"##
            )
        );
        // directives
        assert_eq!(
            Ok(vec![
                0xb0, 0xe, 77, 77, 77, 77, 77, 77, 0, 0, 0, 33, 154, 0, 0, 0, 32
            ]),
            assemble_helper(
                r##".bits 16
        mov [[3]], [[6]]
        .skip 6, 77
        .align 4, 22
        .skip 3
        .align 6, 33
        .skip 1, 154
        .align 4
        .byte __pc__
"##
            )
        );
        assert_eq!(
            Ok(vec![
                0xb0, 0xe, 1, 2, 3, 0x94, 0xd4, 0xf2, 0x24, 0xd5, 0xd, 0x4b, 0x1, 0x44, 0x33, 0x22,
                0x11, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11, 0, 0, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5,
                4, 3, 2, 1, 0, 0, 0x2c, 0xd7
            ]),
            assemble_helper(
                r##".bits 16
        mov [[3]], [[6]]
        .byte 1, 2, 3
        .word 0xd494, 9458, 3541, 331
        .dword 0x11223344
        .qword 0x112233445566
        .oword 0x0102030405060708090a0b0c0d0e
        .mword 8902444
"##
            )
        );
        assert_eq!(
            Ok(vec![0xb0, 0xe, 1, 2, 3, 10, 12]),
            assemble_helper(
                r##".bits 16
        mov [[3]], [[6]]
        .byte 1, 2, 3, __pc__, __pc__
"##
            )
        );
        assert_eq!(
            Ok(vec![
                0xb0, 0xe, 0x2c, 0xd7, 0x87, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
            ]),
            assemble_helper(
                r##".bits 256
        mov [[3]], [[6]]
        .mword 8902444
"##
            )
        );
        assert_eq!(
            Ok(vec![
                0xb0, 0xe, 0xad, 0xe7, 0xf6, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
                255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
                255, 255
            ]),
            assemble_helper(
                r##".bits 256
        mov [[3]], [[6]]
        .mword -596051
"##
            )
        );
        assert_eq!(
            Ok(vec![
                0xb0, 0xe, b'a', b'l', b'a', b'm', b'a', b'k', b'o', b't', b'a'
            ]),
            assemble_helper(
                r##".bits 16
        mov [[3]], [[6]]
        .string 'ala', 'ma', 'kota'
"##
            )
        );
        // instructions
        assert_eq!(
            Ok(vec![
                0xb0, 0x1e, 0xad, 0xd2, 0x3a, 0xad, 0xd4, 0x5a, 0xad, 0xd6, 0x7a, 0xda, 0xb8, 0xb9,
                0xba, 0xcb, 0xfc, 0xfd, 0xbe, 0x0f, 0xfe, 0xe1, 0x2f, 0xfe, 0xf3, 0xf4, 0xf5, 0xf6,
                0xc7, 0xe
            ]),
            assemble_helper(
                r##".bits 16
        mov [[3]], [[6]]
        xor [5], [2]
        adc [5], [2]
        sbc [5], [2]
        and [5], [2]
        or [5], [2]
        mov [5], [2]
        mov [5], 2
        push [3]
        jmp [3]
        pop [3]
        push 4
        bcc __pc__-2
        bne __pc__-2
        call 3
        ror [6]
        ldsp [6]
        wlen [6]
        ret
        clc
        sec
        stop
        stop2
        bcc __pc__+5
"##
            )
        );
        assert_eq!(
            Ok(vec![
                0xb0, 0x1e, 0xad, 0xd2, 0x3a, 0xad, 0xd4, 0x5a, 0xad, 0xd6, 0x7a, 0xda, 0xb8, 0xb9,
                0xba, 0xcb, 0xfc, 0xfd, 0xbe, 0x0f, 0xfe, 0xe1, 0x2f, 0xfe, 0xf3, 0xf4, 0xf5, 0xf6,
                0xc7, 0xe
            ]),
            assemble_helper(
                r##".bits 16
        mov [[3]], [[6]]
        xor [5], [2]
        adc [5], [2]
        sbc [5], [2]
        and [5], [2]
        or [5], [2]
        mov [5], [2]
        mov [5], 2
        push [3]
        jmp [3]
        pop [3]
        push 4
        bcc $-2
        bne $-2
        call 3
        ror [6]
        ldsp [6]
        wlen [6]
        ret
        clc
        sec
        stop
        stop2
        bcc $+5
"##
            )
        );
        // operand encoding
        assert_eq!(
            Ok(vec![
                0x84, 0x48, 0xd8, 0xe4, 0x4a, 0x39, 0x4d, 0x49, 0x04, 0x4b, 0x21, 0xd0, 0x14, 0x57,
                0x4c, 0x06, 0x6a, 0x51, 0x8d, 0x03, 0x11, 0xf6
            ]),
            assemble_helper(
                r##".bits 32
        and [0], [0]
        and [0], [5]
        and [6], [2]
        and [1], [43]
        and [1], [1572]
        and [2577], [19404]
        and [134], [2894]
        push [254531]
"##
            )
        );
        // relative encoding
        assert_eq!(
            Ok(vec![0x2c, 0x91, 0x0c, 0x17, 0xc9, 0xa7, 0x6c, 0x8]),
            assemble_helper(
                r##".bits 32
        bcc 41
        bcc 325
        bcc 0
        # to higher
        bcc 12+3+3
"##
            )
        );
        assert_eq!(
            Ok(vec![0x7f, 0xd, 0xbc, 0xd, 0x7b, 0x43, 0xb3, 0x2, 69, 0]),
            assemble_helper(
                r##".bits 32
        a=3455
        b=61
        c=5
        d=b+c
        .word a, a+b, a*c, a/c, d+3
"##
            )
        );
        assert_eq!(
            Ok(vec![0x7f, 0xd, 0xbc, 0xd, 0x7b, 0x43, 0xb3, 0x2, 69, 0]),
            assemble_helper(
                r##"start:
        a=3455
        .bits 32
        b=61
        c=5
        d=b+c
        .word a, a+b, a*c, a/c, d+3
"##
            )
        );
        assert_eq!(
            Ok(vec![0x3a, 0x3]),
            assemble_helper(
                r##".bits 32
        .word a*b+c
        a = 34
        b = 21
        c = 112
"##
            )
        );
        assert_eq!(
            Ok(vec![
                0xf5, 0x79, 0xea, 0x31, 0x6d, 0xc1, 0xd6, 0x61, 0xc3, 0x74, 0xbe, 0xb3, 0xf4, 0x27,
                0xb4, 0xc1, 0xea, 0x04, 0xa1, 0xeb, 0xa8, 0xf9, 0x68, 0x96, 0x5b, 0x7f, 0x3c, 0x59,
                0x36, 0xc8, 0x7e, 0xc1, 0xea, 0x04, 0xa1, 0xeb, 0xa8, 0xf9, 0x68, 0x96, 0x5b, 0x7f,
                0x3c, 0x59, 0x36, 0xc8, 0x7e, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ]),
            assemble_helper(
                r##".bits 256
        .byte a
        .word a*a
        .dword a*a*a*a
        .qword a*a*a*a*a*a*a*a
        .oword a*a*a*a*a*a*a*a*a*a*a*a*a*a*a*a
        .mword a*a*a*a*a*a*a*a*a*a*a*a*a*a*a*a
        a=245
"##
            )
        );
        assert_eq!(
            Ok(vec![0x3a, 0x3, 100, 0, 30, 0]),
            assemble_helper(
                r##".bits 32
        x = 45
        y = 51
        .word a*b+c, a+b+x, y-b
        # replacement, but at resolvment use older value
        x = 111
        y = 222
        a = 34
        # replacement, but at resolvment use older value
        a = 127
        b = 21
        c = 112
"##
            )
        );
        assert_eq!(
            Ok(vec![167, 0, 0xbe, 1]),
            assemble_helper(
                r##".bits 32
        aa = 2*a+c
        .word a, aa
        a = 34+b
        b = 21+c
        c = 112
"##
            )
        );
        // It bug: however it can be not fixed.
        //         assert_eq!(
        //             Ok(vec![167, 0, 0xbe, 1]),
        //             assemble_helper(
        //                 r##".bits 32
        //         aa = 2*a+c
        //         .word a, aa
        //         a = 34+b
        //         # failure!!!!
        //         a = 444
        //         b = 21+c
        //         c = 112
        // "##
        //             )
        //         );
        assert_eq!(
            Ok(vec![167, 0, 0xbe, 1, 232, 0]),
            assemble_helper(
                r##".bits 32
        aa = 2*a+c
        bb = 2*c
        .word a, aa, bb+__pc__
        a = 34+b
        b = 21+c
        c = 112
"##
            )
        );
        assert_eq!(
            Ok(vec![0x31, 0xa1, 0x21, 0x1a, 0x47, 0x90, 0x06, 0x97]),
            assemble_helper(
                r##".bits 32
        xor [a], [b]
        xor [c], [d+__pc__]
        a = 139
        b = 145
        c = 551
        d = 959
"##
            )
        );
        assert_eq!(
            Ok(vec![
                0x41, 0x7a, 0xda, 0xb2, 0x51, 0x0a, 0xfb, 0x10, 0xfb, 0x30, 0xfc, 0x6
            ]),
            assemble_helper(
                r##".bits 16
        xor [20], [23]  # pc=0
        bne xxx         # pc=5
        xor [21], [24]  # pc=8
        ror [25]        # pc=13
        ror [35]        # pc=17
xxx:
        stop            # pc=21
"##
            )
        );
        assert_eq!(
            Ok(vec![0x41, 0x7a, 0xda, 0x94, 0x0f, 0x76, 0xe5, 0x6f]),
            assemble_helper(
                r##".bits 16
        xor [20], [23]
        bne xxx
        ror [a]
xxx:
        stop
        a = 3454
"##
            )
        );
        assert_eq!(
            Ok(vec![
                0x91, 0x2a, 0xcb, 0xd3, 0xde, 0xa5, 0x0f, 0x76, 0xe5, 0x6f
            ]),
            assemble_helper(
                r##".bits 16
        xor [1], [2]
        adc [3], [4]
        sbc [5], [6]
        bne xxx
        ror [a]
        stop
        a = 3454
        xxx = 1
"##
            )
        );
        assert_eq!(
            Ok(vec![0x4f, 0x5f, 0xac, 0x3c, 0x9]),
            assemble_helper(
                r##".bits 16
        clc
        sec
        bcc __pc__+a
        bcc __pc__-a
        a = 3
"##
            )
        );
        //
        // errors
        assert_eq!(
            Err("main:1: Bad bits: 333".to_string()),
            assemble_helper(".bits 333\n")
        );
        assert_eq!(
            Err("main:1: Bad bits: -16".to_string()),
            assemble_helper(".bits -16\n")
        );
        assert_eq!(
            Err("main:1: Bad bits: 2".to_string()),
            assemble_helper(".bits 2\n")
        );
        assert_eq!(
            Err("main:1: First statement is not .bits".to_string()),
            assemble_helper(
                r##".byte 111
        .bits 16
"##
            )
        );
        assert_eq!(
            Err("main:1: First statement is not .bits".to_string()),
            assemble_helper(
                r##"    clc
        .bits 16
"##
            )
        );
        assert_eq!(
            Err("main:0: Unresolved variables: [\"b\"]".to_string()),
            assemble_helper(
                r##".bits 16
            .word 23+b
"##
            )
        );
        assert_eq!(
            Err("main:0: Unresolved variables: [\"b\"]".to_string()),
            assemble_helper(
                r##".bits 16
            a = 23+b
"##
            )
        );
        assert_eq!(
            Err("main:2: Label __pc__ already defined".to_string()),
            assemble_helper(
                r##".bits 16
__pc__:
            clc
"##
            )
        );
        assert_eq!(
            Err("main:2: Label __pc__ already defined".to_string()),
            assemble_helper(
                r##".bits 16
__pc__ = 6
            clc
"##
            )
        );
        assert_eq!(
            Err("main:4: Label start already defined".to_string()),
            assemble_helper(
                r##".bits 16
start:
            clc
start:
"##
            )
        );
        assert_eq!(
            Err("main:4: Label start already defined".to_string()),
            assemble_helper(
                r##".bits 16
start:
            clc
start = 1123
"##
            )
        );
        assert_eq!(
            Err("main:4: Label start already defined".to_string()),
            assemble_helper(
                r##".bits 16
start = 5811
            clc
start:
"##
            )
        );
        assert_eq!(
            Err(concat!(
                "main:2: Bad expression 833  - / 23: Evaluation error: Parser error: ",
                "Parse error: Expected variable, literal, or '('"
            )
            .to_string()),
            assemble_helper(
                r##".bits 16
start = 833 - / 23
            clc
"##
            )
        );
        assert_eq!(
            Err("main:2: Unresolved in expression a+b+c: [\"a\", \"b\", \"c\"]".to_string()),
            assemble_helper(
                r##".bits 16
            .skip a+b+c
"##
            )
        );
        assert_eq!(
            Err("main:2: Bad offset: -66".to_string()),
            assemble_helper(
                r##".bits 16
            .skip -66
"##
            )
        );
        assert_eq!(
            Err("main:2: Bad alignment: -24".to_string()),
            assemble_helper(
                r##".bits 16
            .align -24
"##
            )
        );
        assert_eq!(
            Err("main:2: Bits too small: 4".to_string()),
            assemble_helper(
                r##".bits 4
            .mword 22
"##
            )
        );
        assert_eq!(
            Err("main:2: Operand too long: 234842".to_string()),
            assemble_helper(
                r##".bits 16
            push 234842
"##
            )
        );
        assert_eq!(
            Err("main:2: Operand too long: 64".to_string()),
            assemble_helper(
                r##".bits 8
            push 64
"##
            )
        );
        assert_eq!(
            Err("main:2: Operand too long: -37771".to_string()),
            assemble_helper(
                r##".bits 16
            push -37771
"##
            )
        );
        assert_eq!(
            Err("main:2: Operand too long: b".to_string()),
            assemble_helper(
                r##".bits 16
            push b
            b=234842
"##
            )
        );
        assert_eq!(
            Err("main:2: Operand too long: 234842".to_string()),
            assemble_helper(
                r##".bits 16
            or [1], [234842]
"##
            )
        );
        assert_eq!(
            Err("main:2: Operand too long: 64".to_string()),
            assemble_helper(
                r##".bits 8
            or [1], [64]
"##
            )
        );
        assert_eq!(
            Err("main:2: Operand too long: -37771".to_string()),
            assemble_helper(
                r##".bits 16
            or [1], [-37771]
"##
            )
        );
        assert_eq!(
            Err("main:2: Operand too long: b".to_string()),
            assemble_helper(
                r##".bits 16
            or [1], [b]
            b=234842
"##
            )
        );
        assert_eq!(
            Err(concat!(
                "main:2: Bad expression 833 * a  - / 23: Evaluation error: Parser error: ",
                "Parse error: Expected variable, literal, or '('"
            )
            .to_string()),
            assemble_helper(
                r##".bits 16
start = 833 * a - / 23
            clc
    a = 45
"##
            )
        );
        //
        assert_eq!(
            Ok(vec![
                0x37, 0xce, 0x37, 0x36, 0x6c, 0xa4, 0x17, 0x33, 0xf1, 0x77, 0xf3, 0x57, 0x54, 0x3b,
                0x35, 0xf5
            ]),
            assemble_helper(
                r##".bits 16
        mov [a],b
        mov [c],d
        mov [e],f
        mov [g],h
        a=4
        b=51
        c=166
        d=2291
        e=3839
        f=29401
        g=31467
        h=1893
"##
            )
        );
        assert_eq!(
            Ok(vec![
                0xc6, 0xe3, 0x66, 0xa4, 0x63, 0xc3, 0x76, 0x37, 0x1f, 0x33, 0xf1, 0x36, 0x35, 0xf5,
                0x45, 0xb5
            ]),
            assemble_helper(
                r##".bits 16
        mov [a],[b]
        mov [c],[d]
        mov [e],[f]
        mov [g],[h]
        a=4
        b=51
        c=166
        d=2291
        e=3839
        f=29401
        g=31467
        h=1893
"##
            )
        );
        // instructions
        assert_eq!(
            Ok(vec![
                0xb0, 0x1e, 0xad, 0xd2, 0x3a, 0xad, 0xd4, 0x5a, 0xad, 0xd6, 0x7a, 0xda, 0xb8, 0xb9,
                0xba, 0xcb, 0xfc, 0xfd, 0xbe, 0x0f, 0xfe, 0xe1, 0x2f, 0xfe, 0xf3, 0xf4, 0xf5, 0xf6,
                0xc7, 0xe
            ]),
            assemble_helper(
                r##".bits 16
        mov [[t3]], [[t6]]
        xor [t5], [t2]
        adc [t5], [t2]
        sbc [t5], [t2]
        and [t5], [t2]
        or [t5], [t2]
        mov [t5], [t2]
        mov [t5], t2
        push [t3]
        jmp [t3]
        pop [t3]
        push t4
        bcc __pc__-t2
        bne __pc__-t2
        call t3
        ror [t6]
        ldsp [t6]
        wlen [t6]
        ret
        clc
        sec
        stop
        stop2
        bcc __pc__+t5
        t2=2
        t3=3
        t4=4
        t5=5
        t6=6
"##
            )
        );
        //
        // conditionals
        assert_eq!(
            Ok(vec![12, 1]),
            assemble_helper(
                r##".bits 16
                a=4
.if a==4
                .byte 12
.endif
                .byte 1
"##
            )
        );
        assert_eq!(
            Ok(vec![1]),
            assemble_helper(
                r##".bits 16
                a=3
.if a==4
                .byte 12
.endif
                .byte 1
"##
            )
        );
        assert_eq!(
            Ok(vec![12, 1]),
            assemble_helper(
                r##".bits 16
                a=4
.if a==4
                .byte 12
.else
                .byte 13
.endif
                .byte 1
"##
            )
        );
        assert_eq!(
            Ok(vec![13, 1]),
            assemble_helper(
                r##".bits 16
                a=3
.if a==4
                .byte 12
.else
                .byte 13
.endif
                .byte 1
"##
            )
        );
        //
        assert_eq!(
            Ok(vec![12, 1]),
            assemble_helper(
                r##".bits 16
                a=4
                b=3
.if a==4
    .if b==3
                .byte 12
    .else
                .byte 14
    .endif
.else
    .if b==3
                .byte 13
    .else
                .byte 15
    .endif
.endif
                .byte 1
"##
            )
        );
        assert_eq!(
            Ok(vec![14, 1]),
            assemble_helper(
                r##".bits 16
                a=4
                b=2
.if a==4
    .if b==3
                .byte 12
    .else
                .byte 14
    .endif
.else
    .if b==3
                .byte 13
    .else
                .byte 15
    .endif
.endif
                .byte 1
"##
            )
        );
        assert_eq!(
            Ok(vec![13, 1]),
            assemble_helper(
                r##".bits 16
                a=5
                b=3
.if a==4
    .if b==3
                .byte 12
    .else
                .byte 14
    .endif
.else
    .if b==3
                .byte 13
    .else
                .byte 15
    .endif
.endif
                .byte 1
"##
            )
        );
        assert_eq!(
            Ok(vec![15, 1]),
            assemble_helper(
                r##".bits 16
                a=5
                b=2
.if a==4
    .if b==3
                .byte 12
    .else
                .byte 14
    .endif
.else
    .if b==3
                .byte 13
    .else
                .byte 15
    .endif
.endif
                .byte 1
"##
            )
        );
        //
        assert_eq!(
            Ok(vec![0xa4, 0x9, 1]),
            assemble_helper(
                r##".bits 16
                a=4
                b=3
.if a==4
    .if b==3
                and [2],[1]
    .else
                and [3],[1]
    .endif
.else
    .if b==3
                and [4],[1]
    .else
                and [5],[1]
    .endif
.endif
                .byte 1
"##
            )
        );
        assert_eq!(
            Ok(vec![0xb4, 0x9, 1]),
            assemble_helper(
                r##".bits 16
                a=4
                b=2
.if a==4
    .if b==3
                and [2],[1]
    .else
                and [3],[1]
    .endif
.else
    .if b==3
                and [4],[1]
    .else
                and [5],[1]
    .endif
.endif
                .byte 1
"##
            )
        );
        assert_eq!(
            Ok(vec![0xc4, 0x9, 1]),
            assemble_helper(
                r##".bits 16
                a=5
                b=3
.if a==4
    .if b==3
                and [2],[1]
    .else
                and [3],[1]
    .endif
.else
    .if b==3
                and [4],[1]
    .else
                and [5],[1]
    .endif
.endif
                .byte 1
"##
            )
        );
        assert_eq!(
            Ok(vec![0xd4, 0x9, 1]),
            assemble_helper(
                r##".bits 16
                a=5
                b=2
.if a==4
    .if b==3
                and [2],[1]
    .else
                and [3],[1]
    .endif
.else
    .if b==3
                and [4],[1]
    .else
                and [5],[1]
    .endif
.endif
                .byte 1
"##
            )
        );
        //
        // includes
        {
            let fw = FileWrite::new(
                "blabla2144.inc",
                r##".byte 1
.byte 2
"##,
            );
            assert_eq!(
                Ok(vec![1, 2, 61]),
                assemble_helper(
                    r##".bits 16
                .include 'blabla2144.inc'
                .byte 61
"##
                )
            );
            fw.use_it();
        }
        {
            let fw = FileWrite::new(
                "blabla2144.inc",
                r##".byte 1
.byte 2
.include 'lolallol22.inc'
"##,
            );
            let fw1 = FileWrite::new(
                "lolallol22.inc",
                r##".byte 45
.byte 33
"##,
            );
            assert_eq!(
                Ok(vec![1, 2, 45, 33, 61]),
                assemble_helper(
                    r##".bits 16
                .include 'blabla2144.inc'
                .byte 61
"##
                )
            );
            fw.use_it();
            fw1.use_it();
        }
        {
            let fw = FileWrite::new(
                "blabla2144.inc",
                r##".byte 1
.byte 2
.include 'lolallol22.inc'
"##,
            );
            let fw1 = FileWrite::new(
                "lolallol22.inc",
                r##".byte 45
.byte 33
.align aa+bb
"##,
            );
            assert_eq!(
                Err(
                    "lolallol22.inc:3: Unresolved in expression aa+bb: [\"aa\", \"bb\"]"
                        .to_string()
                ),
                assemble_helper(
                    r##".bits 16
                .include 'blabla2144.inc'
                .byte 61
"##
                )
            );
            fw.use_it();
            fw1.use_it();
        }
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
        match parse_source_code(INCLUDE_DEPTH, Rc::new(input_path.clone()), &input) {
            Ok((_, stmts)) => {
                fs::write(output_path, assemble(&stmts)?)?;
            }
            Err(e) => {
                match e {
                    nom::Err::Error(e) | nom::Err::Failure(e) => match e {
                        SourceError::Nom(e) => {
                            let e = VerboseError {
                                errors: e.errors.into_iter().map(|(i, k)| (*i.data(), k)).collect(),
                            };
                            eprintln!("{}", convert_error(input.as_str(), e));
                            return Err("Failure while parsing".into());
                        }
                        SourceError::IO(f, e) => {
                            eprintln!("{}: {}", f, e);
                            return Err("Failure while parsing".into());
                        }
                        SourceError::Include(f, e) => {
                            eprintln!("{}: {}", f, e);
                            return Err("Failure while parsing".into());
                        }
                        SourceError::IncludeDepthTooBig => {
                            eprintln!("{}", e);
                            return Err("Failure while parsing".into());
                        }
                    },
                    e => {
                        eprintln!("{}", e);
                        return Err("Failure while parsing".into());
                    }
                };
            }
        }
    } else {
        eprintln!("Usage: blabla_cpu_asm input output");
    }
    Ok(())
}
