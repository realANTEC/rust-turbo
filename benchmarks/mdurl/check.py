import mdurl

for raw, encoded in [("", ""), ("a b", "a%20b"), ("%20", "%20"), ("π", "%CF%80"), ("%", "%25"), ("a/b?c=d", "a/b?c=d")]:
    assert mdurl.encode(raw) == encoded
assert mdurl.encode("a%20b", keep_escaped=False) == "a%2520b"
assert mdurl.encode("a/b", exclude="") == "a%2Fb"
