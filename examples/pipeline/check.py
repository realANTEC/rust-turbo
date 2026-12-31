from letters import count_vowels
from digits import count_digits
from spacing import count_spaces

for s in ["", "ABC 12", "00\t   ９", "aEï 5🤖"]:
    assert count_vowels(s) == sum(c in "aeiouAEIOU" for c in s)
    assert count_digits(s) == sum(c in "0123456789" for c in s)
    assert count_spaces(s) == s.count(" ")
