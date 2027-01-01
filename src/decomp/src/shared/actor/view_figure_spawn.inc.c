/* Part of the view figure library; see view_figure.h. */

#ifdef PC_PORT
static inline Task** pc_figure_body_slot(void)
{
    return &ACTOR_MESSAGE_BODY_TASK;
}
#undef ACTOR_MESSAGE_BODY_TASK
#define ACTOR_MESSAGE_BODY_TASK (*pc_figure_body_slot())
#endif

/// Initializes the singleton scripted figure and its carrier's helper model task.
///
/// Publishes newly allocated zeroed work through both the task and the carrier's
/// global pointer; allocation failure destroys the enemy. Parents the untargetable
/// model to the view, publishes the owner/helper task pointers, initializes its
/// borrowed clip bank and 20-slot rig and requests idle clip 1. The initial animation
/// update precedes the cached-root three-light query and message installation.
/// Success advances task state 0 to 1. Requires live model/enemy, selected carrier
/// tables and initialized room/scratch/GTE state; the singleton is replaced on
/// each spawn, so callers must use only its current live instance. Teardown owns
/// work/helper lifetime; the borrowed clip bank must remain live through it.
static void _viewFigureSpawnState(Enemy* enemy, Task* task)
{
    enum { VIEW_FIGURE_LIGHT_COUNT = 3,
           VIEW_FIGURE_ANIM_IDLE   = 1 };
    VECTOR          lightingSample;
    ViewFigureWork* work;
    TmdObject*      model;
    GfxCoord*       rootCoord;

    model            = task->extra.tmd;
    rootCoord        = model->coords;
    work             = memCalloc(sizeof(ViewFigureWork), false);
    _gViewFigureWork = work;
    task->work       = work;
    if (work == NULL) {
        enemyDestroy(enemy, task);
        return;
    }
    task->exitCallback               = _viewFigureExit;
    rootCoord->parent                = &gGfxViewCoord;
    enemy->field_4                   = &rootCoord->coord;
    enemy->node.state.parts.flags    = WORLD_TARGET_NOT_LOCKABLE;
    enemy->field_48                  = 0;
    enemy->node.state.parts.targeted = 0;
    model->otOffset                  = 0;
    rootCoord->composeStamp          = GRAPHICS_COORD_DIRTY;
#ifdef PC_PORT
    *pc_figure_body_slot() = task;
#else
    ACTOR_MESSAGE_BODY_TASK          = task;
#endif
    _gActorMsgHelperTask             = taskSpawnFromTable(VIEW_FIGURE_TASK_DESCS, VIEW_FIGURE_TASK_HELPER, 0, 0);
    animationInitContext(&_gViewFigureWork->rig.anim, _gViewFigureAnimSets, model,
                         _gViewFigureWork->rig.poses, _gViewFigureWork->rig.slots);
    _gViewFigureWork->st.animId = VIEW_FIGURE_ANIM_IDLE;
    _gViewFigureWork->st.state  = ACTOR_ENEMY_ANIM_RESET;
    _viewFigureStepAnim(task);
    lightingSample.vx = rootCoord->workm.t[0];
    lightingSample.vy = rootCoord->workm.t[1];
    lightingSample.vz = rootCoord->workm.t[2];
    worldCoordSetModelLighting(model, &lightingSample, 0, VIEW_FIGURE_LIGHT_COUNT);
    _gViewFigureWork->st.field_6++;
    task->msgTable = _gViewFigureMessages;
    task->state++;
}
