# behaviour: http.client.HTTPSConnection.uses-the-context-of-the-caller
# profiles: full
# known-failure: Kipferl has no ssl module and always checks certificates itself, so it refuses the context of the caller with an error
# known-signature: NotImplementedError: Kipferl does not support an SSL context: it always checks certificates and host names itself
import http.client

own = object()
print(http.client.HTTPSConnection("example.org", context=own)._context is own)
