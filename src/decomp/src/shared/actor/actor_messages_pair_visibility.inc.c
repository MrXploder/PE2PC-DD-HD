/* Part of the actor messages library; see actor_messages.h. */

s32 actorMsgSetPairVisibility(Task* task, s32 msgId, s32 flags, s32 unusedArg)
{
    TmdObject* model;
    TmdObject* helperModel;

#ifdef PC_PORT
    Task* body = ACTOR_MESSAGE_BODY_TASK;
    model = body->extra.tmd;
#else
    model       = ACTOR_MESSAGE_BODY_TASK->extra.tmd;
#endif
    helperModel = _gActorMsgHelperTask->extra.tmd;

    if (flags & ACTOR_MESSAGE_PAIR_SHOW) {
        model->flags       = 0;
        helperModel->flags = 0;
    } else {
        model->flags       = TMD_OBJECT_SKIP_ACTIVE_DRAW;
        helperModel->flags = TMD_OBJECT_SKIP_ACTIVE_DRAW;
    }

    if (flags & ACTOR_MESSAGE_PAIR_SKIP_AUTO_BUFFER) {
        model->flags       |= TMD_OBJECT_SKIP_AUTO_BUFFER;
        helperModel->flags |= TMD_OBJECT_SKIP_AUTO_BUFFER;
    }
    return 0;
}
