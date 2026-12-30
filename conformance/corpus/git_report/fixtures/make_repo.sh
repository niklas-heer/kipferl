set -e
commit() { # date, author, subject
    git add -A
    GIT_AUTHOR_DATE="$1" GIT_COMMITTER_DATE="$1" GIT_AUTHOR_NAME="$2" git commit -q -m "$3"
}
git init -q -b main repo
cd repo
printf 'one\ntwo\n' > notes.txt
commit 2024-01-02T10:00:00+0100 "Ada Example" "Add notes"
printf 'print(1)\n' > app.py
printf 'one\n' > notes.txt
commit 2024-01-04T11:30:00+0100 "Bob Müller" "Add app: say hello"
printf 'a\000b' > blob.bin
commit 2024-01-17T09:00:00+0100 "Ada Example" "Add binary data"
printf 'print(1)\nprint(2)\n' > app.py
commit 2024-01-25T18:45:00+0100 "Ada Example" "Print more"
echo draft > untracked.txt
