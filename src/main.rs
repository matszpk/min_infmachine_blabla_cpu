use min_infmachine_lltk::*;

// BLABLA CPU:
// N - length of word (must be power of 2).
// Registers: R0 (hidden),R1 (hidden),PC,FLAGS (C,Z)
// 
// Instr format:
// Divide into nibbles (4-bit words):
// opcode,[imm0[,imm1,...]]
// encoding of imm:
// [imm0,imm1,imm2,0][imm3,imm4,imm5,0],....[immn-3,immn-2,immn-1,1]
// immx - x'th bit of immediate value. immediates are unsigned.
// 
// Immediate in jumps (including conditional jumps) are relative addresses
// (with sign extension relative immediate).
//     
// version 3:
// 0: ADC [imm1],[imm0]
// 1: AND [imm1],[imm0]
// 2: XOR [imm1],[imm0]
// 3: ROR [imm]
// 4: LD [imm1],[[imm0]]
// 5: MOV [imm1],imm0
// 6: CHC imm        # set Carry=[imm]
// 7: JUMP [imm]
// 8: CALL imm
// 9: MOV [imm1],[imm0]
// 10: LDSP [imm]; load stack position (current address) to [imm]
// 11: BCC imm  # if no carry
// 12: BNE imm  # if not zero
// 13: PUSH [imm]  # push R0
// 14: POP [imm]   # pop R0
// 15: LDSP/PUSH/RET/STOP imm:
//     imm=0: PUSH imm
//     imm=1: LDSP
//     imm=2: WLEN [imm] # store word length to [imm]
//     imm=3: STOP
//
//Default stack position: (1<<N)-1. Stack move backward.
//
// Internals:
// Initialization:
// In mem_address: [0,....,1] - 1 at (2*log2(N)-1) position in mem_address.
// Previous bits of mem_address are zero.
//
// Pack format: [field0_0,field1_0,0,....,field0_n,field1_n,1]
// fieldX_Y - Y'th bit of X'th field.
// 
// Workspace layout:
// In temp_buffer: [stack_space,1,bits_bits,flags,[R0,R1 pack],[PC,SP pack]]

fn main() {
    println!("Hello, world!");
}
