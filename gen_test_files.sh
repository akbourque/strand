#!/usr/bin/env bash
mkdir -p tests/fixtures
cat << 'EOF' > tests/fixtures/basic.txt
Hello, Strand!
This is a standard multi-line text file.

It has empty lines.
And it has some standard punctuation.
EOF

cat << 'EOF' > tests/fixtures/edge_cases.txt
This line is extremely long and will definitely push the horizontal col_offset camera boundary far to the right if you try to navigate to the end of it using the l key or the End key.
Line 2 is short.

Line 4 follows an empty line.
EOF
