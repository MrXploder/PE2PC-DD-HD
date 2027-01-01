typedef struct Entry {
    unsigned status;
    int sector;
    int (*poll)(struct Entry*);
    void (*done)(void);
    void (*cancel)(struct Entry*);
} Entry;

_Static_assert(sizeof(Entry) == 20, "Entry");

int pilot_queue(Entry* entry, int cancelled)
{
    if (cancelled) {
        if (entry->cancel)
            entry->cancel(entry);
        return 0;
    }
    int result = entry->poll(entry);
    if (result && entry->done)
        entry->done();
    return result;
}

unsigned pilot_dispatch(unsigned (**entry)(unsigned), unsigned value)
{
    return (*entry)(value);
}
