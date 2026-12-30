// Attributes of instances, types and modules. vendor/pocketpy.c includes this file.
//
// `items` keeps the attributes in insertion order, like a CPython dict. A deleted item has no
// key until the next resize. Small dicts are searched from the start. Larger ones have a hash
// index of 2 * capacity numbers behind the items; a number is the position of an item plus one.

#define K_NAMEDICT_LINEAR 8

static uint32_t* k_namedict_index(const NameDict* self) {
    return (uint32_t*)(self->items + self->capacity);
}

static uint32_t k_namedict_home(const NameDict* self, py_Name key) {
    uint64_t hash = (uint64_t)(uintptr_t)key * UINT64_C(0x9E3779B97F4A7C15);
    return (uint32_t)(hash >> 32) & (uint32_t)(self->capacity * 2 - 1);
}

// Position of `key` in the index, or of the free place where it belongs
static uint32_t k_namedict_probe(const NameDict* self, py_Name key) {
    const uint32_t* index = k_namedict_index(self);
    uint32_t mask = (uint32_t)(self->capacity * 2 - 1);
    uint32_t i = k_namedict_home(self, key);
    while(index[i] != 0 && self->items[index[i] - 1].key != key) i = (i + 1) & mask;
    return i;
}

static NameDict_KV* k_namedict_find(const NameDict* self, py_Name key) {
    if(self->capacity <= K_NAMEDICT_LINEAR) {
        for(NameDict_KV *kv = self->items, *end = kv + self->used; kv != end; kv++) {
            if(kv->key == key) return kv;
        }
        return NULL;
    }
    uint32_t position = k_namedict_index(self)[k_namedict_probe(self, key)];
    return position == 0 ? NULL : &self->items[position - 1];
}

// Make room for one more item, and drop the deleted ones
static void k_namedict_resize(NameDict* self) {
    NameDict_KV* old = self->items;
    int used = self->used;
    if(self->capacity == 0) self->capacity = 4;
    else if(self->length > self->capacity / 2) self->capacity *= 2;
    size_t size = (size_t)self->capacity * sizeof(NameDict_KV);
    size_t index_size = 0;
    if(self->capacity > K_NAMEDICT_LINEAR) index_size = (size_t)self->capacity * 2 * sizeof(uint32_t);
    self->items = PK_MALLOC(size + index_size);
    if(index_size != 0) memset(k_namedict_index(self), 0, index_size);
    self->used = 0;
    for(int i = 0; i < used; i++) {
        if(old[i].key == NULL) continue;
        self->items[self->used] = old[i];
        self->used++;
        if(index_size != 0) {
            k_namedict_index(self)[k_namedict_probe(self, old[i].key)] = (uint32_t)self->used;
        }
    }
    PK_FREE(old);
}

void NameDict__ctor(NameDict* self) { memset(self, 0, sizeof(NameDict)); }

void NameDict__dtor(NameDict* self) { PK_FREE(self->items); }

py_TValue* NameDict__try_get(NameDict* self, py_Name key) {
    NameDict_KV* kv = k_namedict_find(self, key);
    return kv == NULL ? NULL : &kv->value;
}

bool NameDict__contains(NameDict* self, py_Name key) { return k_namedict_find(self, key) != NULL; }

void NameDict__set(NameDict* self, py_Name key, py_TValue* value) {
    NameDict_KV* kv = k_namedict_find(self, key);
    if(kv != NULL) {
        kv->value = *value;
        return;
    }
    py_TValue copy = *value;  // `value` may be one of the items that move
    if(self->used == self->capacity) k_namedict_resize(self);
    self->items[self->used] = (NameDict_KV){key, copy};
    // the probe reads the key of the new item only through the index, so set the index last
    if(self->capacity > K_NAMEDICT_LINEAR) {
        k_namedict_index(self)[k_namedict_probe(self, key)] = (uint32_t)self->used + 1;
    }
    self->used++;
    self->length++;
}

bool NameDict__del(NameDict* self, py_Name key) {
    NameDict_KV* kv = k_namedict_find(self, key);
    if(kv == NULL) return false;
    if(self->capacity > K_NAMEDICT_LINEAR) {
        // close the gap in the index, so that later items of the same run stay reachable
        uint32_t* index = k_namedict_index(self);
        uint32_t mask = (uint32_t)(self->capacity * 2 - 1);
        uint32_t gap = k_namedict_probe(self, key);
        for(uint32_t i = (gap + 1) & mask; index[i] != 0; i = (i + 1) & mask) {
            uint32_t home = k_namedict_home(self, self->items[index[i] - 1].key);
            if(((i - home) & mask) >= ((i - gap) & mask)) {
                index[gap] = index[i];
                gap = i;
            }
        }
        index[gap] = 0;
    }
    kv->key = NULL;
    kv->value = *py_NIL();
    self->length--;
    while(self->used > 0 && self->items[self->used - 1].key == NULL) self->used--;
    return true;
}

void NameDict__clear(NameDict* self) {
    PK_FREE(self->items);
    NameDict__ctor(self);
}
