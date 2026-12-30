# behaviour: datetime.datetime.strptime.parses-common-log-and-date-formats
from datetime import datetime

for text, form in (
    ("2024-05-06", "%Y-%m-%d"),
    ("06/May/2024:07:08:09 +0200", "%d/%b/%Y:%H:%M:%S %z"),
    ("2024-05-06T07:08:09.25", "%Y-%m-%dT%H:%M:%S.%f"),
    ("May  6 2024 1:05PM", "%b %d %Y %I:%M%p"),
    ("monday, 6 may 24", "%A, %d %B %y"),
    ("12 AM", "%I %p"),
    ("2024 127", "%Y %j"),
    ("2024 19 1", "%Y %W %w"),
    ("2024 W19 1", "%G W%V %u"),
    ("29.2.", "%d.%m."),
    ("2024-05-06 07:08 UTC", "%Y-%m-%d %H:%M %Z"),
    ("2024-05-06Z", "%Y-%m-%d%z"),
):
    try:
        print(text, repr(datetime.strptime(text, form)))
    except ValueError as error:
        print(text, error)
