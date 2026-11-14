"""VT observations must not keep erased content or count CJK as one cell."""
from startup import Session
session=Session.__new__(Session)
session.screen_bytes='\x1b[2;1Habcdefghi\x1b[2;1H日本語\x1b[K'.encode()
assert session.screen_lines()[1].strip()=='日本語'
session.screen_bytes='\x1b[3;1Hcafe\u0301\x1b[3;5H!\x1b[K'.encode()
assert session.screen_lines()[2].strip()=='cafe\u0301!'
session.screen_bytes=b'\x1b[4;1Hobsolete\x1b[4;1H\x1b[J'
assert not session.screen_lines()[3].strip()
print('PASS: terminal erase semantics, wide CJK cells and combining marks')
