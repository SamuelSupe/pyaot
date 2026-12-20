import bisect, heapq, operator, graphlib, colorsys
values = [2, 5, 5, 7]
bisect.insort_left(values, 5)
print(values, bisect.bisect_right(values, 5), bisect.bisect_left(values, 6))
q = [4, 6, 1, 2]
heapq.heapify(q)
heapq.heappush(q, 0)
print(heapq.heappushpop(q, 5), heapq.heappop(q), heapq.nlargest(3, q))
print(list(heapq.merge([1, 5], [2, 2, 6])))
print(operator.itemgetter(1, 0)("ab"), operator.methodcaller("replace", "a", "b")("a cat"))
print(tuple(graphlib.TopologicalSorter({"app": ["lib", "db"], "lib": ["db"]}).static_order()))
print(colorsys.hsv_to_rgb(0.5, 0.25, 0.8))
