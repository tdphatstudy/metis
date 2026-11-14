"""VT observations must not keep erased content or count CJK as one cell."""
from startup import Session
session=Session.__new__(Session)
session.screen_bytes='\x1b[2;1Habcdefghi\x1b[2;1H日本語\x1b[K'.encode()
assert session.screen_lines()[1].strip()=='日本語'
session.screen_bytes='\x1b[3;1Hcafe\u0301\x1b[3;5H!\x1b[K'.encode()
assert session.screen_lines()[2].strip()=='cafe\u0301!'
session.screen_bytes=b'\x1b[4;1Hobsolete\x1b[4;1H\x1b[J'
assert not session.screen_lines()[3].strip()
session.screen_bytes='\x1b[5;1HCafé e\u0301👨‍👩‍👧‍👦🇻🇳\x1b[5;6HViệt Nam\x1b[K'.encode()
assert session.screen_lines()[4].strip()=='Café Việt Nam'
session.screen_bytes='\x1b[6;1H👨‍👩‍👧‍👦🇻🇳👍🏽!'.encode()
assert session.screen_lines()[5].startswith('👨‍👩‍👧‍👦🇻🇳👍🏽!')
session.screen_bytes='\x1b[7;1H🇻🇳\x1b[7;1HA'.encode()
assert session.screen_lines()[6][:3]=='A  '
print('PASS: terminal erase semantics, wide CJK cells and combining marks')
