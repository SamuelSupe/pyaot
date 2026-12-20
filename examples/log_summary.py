"""Read JSON Lines on stdin. Report HTTP errors by service and invalid rows."""
import json
import sys

def summarize(lines):
    counts = {}
    invalid = 0
    for line in lines:
        try:
            record = json.loads(line)
            service = record["service"]
            status = record["status"]
            if not isinstance(service, str) or type(status) is not int:
                raise TypeError("invalid fields")
            if status >= 400:
                counts[service] = counts.get(service, 0) + 1
        except (json.JSONDecodeError, TypeError, KeyError):
            invalid += 1
    return {"errors": counts, "invalid": invalid}

if __name__ == "__main__":
    print(json.dumps(summarize(sys.stdin), ensure_ascii=False, sort_keys=True))
