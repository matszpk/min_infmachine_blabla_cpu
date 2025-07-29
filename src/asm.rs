use std::collections::BTreeMap;
use std::env;
use std::fmt::Debug;
use std::fs;

use nom::{
    IResult, branch::*, bytes::complete as bc, character::complete as cc, character::*,
    combinator::*, error::*, multi::*, sequence::*,
};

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
            many0_count(alt((cc::alphanumeric1, bc::tag("_")))),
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
