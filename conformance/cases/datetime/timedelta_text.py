# behaviour: datetime.timedelta.str-shows-days-and-clock
from datetime import timedelta

for span in (
    timedelta(),
    timedelta(seconds=59),
    timedelta(hours=100, minutes=5),
    timedelta(days=1),
    timedelta(days=-1, hours=2),
    timedelta(days=2, microseconds=1),
    timedelta(seconds=-0.25),
):
    print(str(span), "|", f"{span}", "|", repr(span))
