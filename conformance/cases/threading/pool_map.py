# behaviour: concurrent.futures.ThreadPoolExecutor.map.keeps-the-order
# known-failure: the concurrent package does not exist
# known-signature: ModuleNotFoundError: No module named 'concurrent'
from concurrent.futures import ThreadPoolExecutor

with ThreadPoolExecutor(max_workers=2) as pool:
    print(list(pool.map(str.upper, ["a", "b", "c"])))
    future = pool.submit(divmod, 7, 2)
    print(future.result())
