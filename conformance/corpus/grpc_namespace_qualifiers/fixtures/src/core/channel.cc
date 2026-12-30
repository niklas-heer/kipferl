#include "channel.h"

namespace grpc_core {

#define MAKE(x) grpc_core::Make(x)

const char* kText = "a \" } grpc_core::Text";
/* comment } grpc_core::Comment */

void Run() {
  grpc_core::Channel c;
  ::grpc_core::Channel d;
  if (c == '}') { grpc_core::Stop(); }
}

}  // namespace grpc_core

void Outside() { grpc_core::Run(); }
