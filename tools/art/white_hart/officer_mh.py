"""Optional MakeHuman portrait for the blue officer."""
from officer import allow_margin, joints, build as officer
from human_head import head


def build(pose):
    return officer(pose, head_builder=head)


figure = build
