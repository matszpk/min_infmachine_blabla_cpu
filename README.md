## BLABLA CPU

The simple any bit CPU written for MinInfMachine. Bitness can be any number of power of 2.
This CPU is example MinInfMachine for learning about same machine.

## HOW TO RUN.

Generate BLABLA CPU machine using command:

```
blabla_cpu_gen BITSBITS [OPT] > machine.toml
```

where BITSBITS is bits of bits: word length in bits is `2^BITSBITS`. OPT is `false` or `true`
it enables or disable optimizations.

Now machine has been generated then you can run it with program that will be placed in
main memory by min_infmachine_exec:

```
min_infmachine_exec -M machine.toml -m PROGRAM
```

where `PROGRAM` is binaries of BLABLA program. It can be built by using `blabla_cpu_asm`.

Simple example of usage with example `program/mul.blasm`:

```
./target/release/blabla_cpu_gen 5 true > machine.toml # generate 32-bit machine
./target/release/blabla_cpu_asm ./programs/mul.blasm mul.blbin # built multiply program
# execute MinInfMachine in debug mode
min_infmachine_exec -D -M machine.toml -m mul.blbin
```

In min_infmachine_exec in debug mode:

```
# put two arguments to memory (start from address 4 -> 16 byte)
putmem 16 4849196 7794821
# execute
exec
# print result
mem 8 16 d8
# exit
exit
```

## Architecture.

The BLABLA CPU instruction format is string of nibbles (4-bit packs) in form:

```
[ opcode, [extra_opcode], [imm0], [imm1]]
```

where imm0 and imm1 are optional. Extra opcode must be added if opcode=15.
Imm0 and Imm1 are unsigned immediate values encoded in form:
```
[imm: [t0, 0, t1, 0, t2, ..., tn, 1]
```

where t0,t1 are 3-bit packs. Sample encoding:

The BLABLA CPU provides program counter and two flags (carry in 0 bit and zero in 1 bit).
Addressing in BLABLA CPU is word addressing (not byte addressing like all other CPUs).
The BLABLA CPU can handle direct addressing (word in given immediate address)
marked as `[imm0]` and indirect addressing (word in given in address in word in immediate address)
marked as `[[imm0]]`.
The BLABLA CPU provides 23 instructions:

```
0: MOV [[imm0]],[[imm1]] - [[imm0]]=[[imm1]].
1: XOR [imm0],[imm1] - [imm0] = [imm0] XOR [imm1].
2: ADC [imm0],[imm1] - [imm0] = [imm0] + [imm1] + carry. Set carry.
3: SBC [imm0],[imm1] - [imm0] = [imm0] - [imm1] - 1 + carry. Set carry.
4: AND [imm0],[imm1] - [imm0] = [imm0] AND [imm1].
5: OR [imm0],[imm1] - [imm0] = [imm0] OR [imm1].
6: MOV [imm0],[imm1] - [imm0] = [imm1].
7: MOV [imm1],imm0 - [imm0] = imm1.
8: PUSH [imm] - load stack position (current address) to [imm].
9: JMP [imm] - jump to address [imm].
10: POP [imm] - pop word from stack to [imm].
11: PUSH imm - push imm word to stack.
12: BCC imm - jump if carry flag is zero to address imm.
13: BNE imm - jump if zero flag is zero to address imm.
14: CALL imm - CALL routine in address imm (push current PC to stack make jump).
15: LDSP/PUSH/RET/STOP opcode2:
    0: ROR [imm] - [imm0] = ([imm0]<<1)|(carry), carry=[imm0]>>(wordlen-1)
    1: LDSP [imm] - load stack pointer to [imm].
    2: WLEN [imm] - store word length to [imm].
    3: RET - return from routine.
    4: CLC - carry=0.
    5: SEC - carry=1.
    6: STOP - stop machine.
    7: STOP - stop machine.
```

In conditional jumps (BCC,BNE) immediates are signed. In this case first bit of immediate
is sign of immediate. Rest of immediate is value. Signed immediate is encoded in form:
```
if (value&1)==0: value>>1
else (value&1)==1: -(value>>1)-1
```

Flag C modified by ADC, SBC, ROR, CLC, SEC.
FLag Z modified by MOV, XOR, ADC, SBC, AND, OR, PUSH, POP, LDSP, WLEN.

### Assembler

Assembler:
Symbols are labels and variables. Variables are used only while assemblying and they are
symbols with values (likewise labels).
Special label is '__pc__' or '$'. It is current position.
__pc__ is current position points to nibble (4-bit word) in generated code.
Variables can be defined multiple times. Labels and variables can defined later after
first usage. They will be resolved later and code changes going to be applied.

BUG: If variable depends on other label of variable and first and second not resolved
at first usage then calculation includes later value of other defined variable at
defined at first usage of first variable.

Directives aligns current position to byte.
Labels and variables identifier are C language  style identifiers
(first character is '_' or alphabetic and next can be '_', alphanumeric).
Directives:
```
.bits BITS - specify minimal number of bits for machine. It must be power of 2.
This directive must be first before instruction or other directive.
.align ALIGN[, FILL] - aligns position to given ALIGN-byte boundary with filling by FILL
byte value.
.skip OFFSET[, FILL] - skips position by OFFSET with filling by FILL byte value.
Offset must be non-negative.
.space OFFSET[, FILL] - same as .skip.
.string 'string1',.... - put strings in UTF-8.
.include 'file' - include file to source.
.if COND/.else/.endif - conditional.
.error 'error' - throw user error.
Data directives:
directive DATA0,DATA1,...... - put to code data.
'.byte', '.int8' - put bytes. Element are bytes.
'.word', '.int16' - put words. Element are 16-bit words.
'.dword', '.int32' - put double words. Element are 32-bit words.
'.qword', '.int64' - put quad words. Element are 64-bit words.
'.oword', '.int128' - put octo words. Element are 128-bit words.
'.mword', '.mint' - put machine words. Element are machine bit words.
```

Mnemonic are in lowercase.
Instruction formats:
```
mov [[dest]], [[source]]
xor [dest], [source]
adc [dest], [source]
sbc [dest], [source]
and [dest], [source]
or [dest], [source]
mov [dest], [source]
mov [dest], value
push [source]
jmp [addr]
pop [dest]
push value
bcc code_pos
bne code_pos
call code_pos
ror [dest]
ldsp [dest]
wlen [dest]
ret
clc
sec
stop
stop2
'dest' is destination, 'source' source, 'value' is immediate value, 'code_pos' code position,
'addr' - address (for indirect address).
```
