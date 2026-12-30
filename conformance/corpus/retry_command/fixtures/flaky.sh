# Fails until it has been called $1 times.
echo x >> calls.txt
if [ "$(wc -l < calls.txt)" -lt "$1" ]; then
    echo "not yet" >&2
    exit 1
fi
echo "worked on call $1"
