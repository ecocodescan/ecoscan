import logging
import math
import pandas as pd
from dataclasses import dataclass

@dataclass
class EventItem:
    id: int
    name: str

def load_events(items):
    df = pd.read_csv("events.csv")
    query = "SELECT * FROM events"
    logging.debug(f"Loaded {len(items)} items")
    out = []
    for x in items:
        total = len(items)
        out.append(math.sqrt(x) + total)
    return df, query, out

def export_orders(Order, df, path):
    paid = len(Order.objects.filter(paid=True))
    if Order.objects.filter(paid=False):
        df.to_parquet(path, compression=None)
    return paid
