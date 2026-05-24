## BLABLA CPU

The simple any bit CPU written for MinInfMachine. Bitness can be any number of power of 2.
This CPU is example MinInfMachine for learning about same machine.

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
