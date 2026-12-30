def area(shapes):
  # sum of areas
  total = 0   
  for shape in shapes:
	if shape["kind"] == "square":
		total += shape["side"] ** 2
	else:
		  # everything else
		total += (shape["w"] *
				  shape["h"])
  return total


class Box:
   """A box.

   Two lines.
   """

   def __init__(self):
       self.items = [
         1,
         2]



