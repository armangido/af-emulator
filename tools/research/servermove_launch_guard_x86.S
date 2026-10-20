# Original launch-scoped policy guard; GNU as --32, Intel syntax.
# Embedded by tgame_servermove_v5.py; runtime users need only Python.
# 0x11223344 is the RW state-table VA relocation.
# forced=0x008F27EB; legacy=0x008F295B.
# Revision 4 checks only squared vertical error at native ESP+0x1C.
# With small vertical error, protected flights ACK the simulation without
# adopting stale client XY; large vertical error takes native adjustment.
# The explicit near-JBE relocation below is patched to native ACK 0x008F2AF2
# by the Python emitter. Earlier v3 guard bytes remain available for upgrades.
# Preserve native EBP forced adjustments. Track 64 controller/pawn flights;
# full table falls back to native. Grounded updates or pawn changes clear state.
.intel_syntax noprefix
.code32
.global _start
_start:
 test ebp,ebp
 jne forced
 test edi,edi
 je native
 push eax
 push ecx
 push edx
 mov edx,0x11223344
 mov ecx,64
 xor eax,eax
scan:
 cmp DWORD PTR [edx],esi
 je found
 cmp DWORD PTR [edx+8],0
 jne next
 test eax,eax
 jne next
 mov eax,edx
next:
 add edx,16
 loop scan
 test eax,eax
 je fallback
 mov edx,eax
 mov DWORD PTR [edx],esi
 mov DWORD PTR [edx+4],edi
 and DWORD PTR [edx+8],0
found:
 cmp DWORD PTR [edx+4],edi
 je physics
 mov DWORD PTR [edx+4],edi
 and DWORD PTR [edx+8],0
physics:
 cmp BYTE PTR [edi+0x94],2
 je airborne
 and DWORD PTR [edx+8],0
 jmp fallback
airborne:
 mov eax,DWORD PTR [edi+0x148]
 mov ecx,DWORD PTR [edx+12]
 mov DWORD PTR [edx+12],eax
 cmp BYTE PTR [esp+0x58],0
 je fallback
 test BYTE PTR [esi+0x384],2
 je boost
 test eax,eax
 jle active
 cmp eax,DWORD PTR [edi+0x2a8]
 jg active
 cmp eax,ecx
 jle active
 and DWORD PTR [edx+8],0
 jmp fallback
boost:
 mov eax,DWORD PTR [edi+0x2a8]
 test eax,eax
 jle active
 cmp eax,0x7f800000
 jae active
 mov ecx,DWORD PTR [edi+0x148]
 cmp ecx,0x7f800000
 jae active
 cmp ecx,eax
 jle active
 or DWORD PTR [edx+8],1
active:
 cmp DWORD PTR [edx+8],0
 je fallback
 pop edx
 pop ecx
 pop eax
 movss xmm3,DWORD PTR [esp+0x1c]
 mulss xmm3,xmm3
 comiss xmm3,DWORD PTR ds:0x1a13e84
 # JBE rel32 (not a short branch): assembler-compatible placeholder.
 # The installer writes target 0x008F2AF2 relative to this operand.
 .byte 0x0f, 0x86
 .long 0xfffffffc
 jmp forced
fallback:
 pop edx
 pop ecx
 pop eax
native:
 test ebp,ebp
 je legacy
 jmp forced
