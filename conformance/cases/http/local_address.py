# behaviour: http.client.HTTPConnection.binds-to-a-local-address
# behaviour: http.client.HTTPSConnection.binds-to-a-local-address
# profiles: full
# known-failure: Kipferl cannot choose the local address of a connection, so it refuses source_address with an error
# known-about: http.client.HTTPConnection, http.client.HTTPSConnection
# known-signature: NotImplementedError: Kipferl does not support source_address: the system chooses the local address of a connection
# known-when: a call passes source_address or a local address
# known-words: source_address
import http.client

print(http.client.HTTPConnection("example.org", source_address=("127.0.0.1", 0)).source_address)
print(http.client.HTTPSConnection("example.org", source_address=("127.0.0.1", 0)).source_address)
