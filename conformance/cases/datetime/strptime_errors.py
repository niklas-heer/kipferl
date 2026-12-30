# behaviour: datetime.datetime.strptime.explains-what-does-not-match
from datetime import datetime

for text, form in (
    ("today", "%Y-%m-%d"),
    ("2024-05-06 extra", "%Y-%m-%d"),
    ("2024-02-30", "%Y-%m-%d"),
    ("2024-13-01", "%Y-%m-%d"),
    ("2024", "%Y %q"),
    ("2024 19", "%G %V"),
    ("it's", "%Y"),
):
    try:
        datetime.strptime(text, form)
    except ValueError as error:
        print(error)
try:
    datetime.strptime(20240506, "%Y%m%d")
except TypeError as error:
    print(error)
