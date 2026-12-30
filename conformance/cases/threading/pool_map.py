# behaviour: concurrent.futures.ThreadPoolExecutor.map.keeps-the-order
# known-failure: the concurrent.futures module does not exist
# known-signature: ImportError: No module named 'concurrent.futures'
from concurrent.futures import ThreadPoolExecutor

with ThreadPoolExecutor(max_workers=2) as pool:
    print(list(pool.map(str.upper, ["a", "b", "c"])))
    future = pool.submit(divmod, 7, 2)
    print(future.result())
