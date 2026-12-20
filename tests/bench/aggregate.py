from log_summary import summarize
import json

def compute(n):
    lines = ['{"service":"a","status":500}', '{"service":"支付","status":200}',
             '{"service":"b","status":404}', '{bad}'] * n
    return json.dumps(summarize(lines), ensure_ascii=False, sort_keys=True)
