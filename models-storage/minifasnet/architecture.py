# MiniFASNet network definitions, for converting the published weights to ONNX.
#
# Copied from minivision-ai/Silent-Face-Anti-Spoofing, file src/model_lib/MiniFASNet.py at
# commit b6d5f04ad78778917853b25c778acef6d5626d15 (author zhuying, Minivision), licensed
# under the Apache License 2.0; the licence text is in the LICENSE file next to this one.
#
# Changes made for FacePay POS (2026-11-20): kept only the two networks whose weights are
# used (MiniFASNetV2 and MiniFASNetV1SE) and the blocks they need; removed L2Norm and the
# MiniFASNetV1 and MiniFASNetV2SE factories; built the residual channel lists with a helper
# instead of literal tables; layer names are unchanged, so they still match the published
# state dicts.

import torch
from torch.nn import AdaptiveAvgPool2d
from torch.nn import BatchNorm1d
from torch.nn import BatchNorm2d
from torch.nn import Conv2d
from torch.nn import Linear
from torch.nn import Module
from torch.nn import PReLU
from torch.nn import ReLU
from torch.nn import Sequential
from torch.nn import Sigmoid


class Flatten(Module):
    def forward(self, input):
        return input.view(input.size(0), -1)


class Conv_block(Module):
    def __init__(self, in_c, out_c, kernel=(1, 1), stride=(1, 1), padding=(0, 0), groups=1):
        super().__init__()
        self.conv = Conv2d(
            in_c,
            out_c,
            kernel_size=kernel,
            groups=groups,
            stride=stride,
            padding=padding,
            bias=False,
        )
        self.bn = BatchNorm2d(out_c)
        self.prelu = PReLU(out_c)

    def forward(self, x):
        return self.prelu(self.bn(self.conv(x)))


class Linear_block(Module):
    def __init__(self, in_c, out_c, kernel=(1, 1), stride=(1, 1), padding=(0, 0), groups=1):
        super().__init__()
        self.conv = Conv2d(
            in_c,
            out_channels=out_c,
            kernel_size=kernel,
            groups=groups,
            stride=stride,
            padding=padding,
            bias=False,
        )
        self.bn = BatchNorm2d(out_c)

    def forward(self, x):
        return self.bn(self.conv(x))


class Depth_Wise(Module):
    def __init__(self, c1, c2, c3, residual=False, kernel=(3, 3), stride=(2, 2), padding=(1, 1), groups=1):
        super().__init__()
        c1_in, c1_out = c1
        c2_in, c2_out = c2
        c3_in, c3_out = c3
        self.conv = Conv_block(c1_in, out_c=c1_out, kernel=(1, 1), padding=(0, 0), stride=(1, 1))
        self.conv_dw = Conv_block(c2_in, c2_out, groups=c2_in, kernel=kernel, padding=padding, stride=stride)
        self.project = Linear_block(c3_in, c3_out, kernel=(1, 1), padding=(0, 0), stride=(1, 1))
        self.residual = residual

    def forward(self, x):
        short_cut = x
        x = self.project(self.conv_dw(self.conv(x)))
        return short_cut + x if self.residual else x


class Residual(Module):
    def __init__(self, c1, c2, c3, num_block, groups, kernel=(3, 3), stride=(1, 1), padding=(1, 1)):
        super().__init__()
        modules = [
            Depth_Wise(c1[i], c2[i], c3[i], residual=True, kernel=kernel, padding=padding, stride=stride, groups=groups)
            for i in range(num_block)
        ]
        self.model = Sequential(*modules)

    def forward(self, x):
        return self.model(x)


class SEModule(Module):
    def __init__(self, channels, reduction):
        super().__init__()
        self.avg_pool = AdaptiveAvgPool2d(1)
        self.fc1 = Conv2d(channels, channels // reduction, kernel_size=1, padding=0, bias=False)
        self.bn1 = BatchNorm2d(channels // reduction)
        self.relu = ReLU(inplace=True)
        self.fc2 = Conv2d(channels // reduction, channels, kernel_size=1, padding=0, bias=False)
        self.bn2 = BatchNorm2d(channels)
        self.sigmoid = Sigmoid()

    def forward(self, x):
        module_input = x
        x = self.relu(self.bn1(self.fc1(self.avg_pool(x))))
        x = self.sigmoid(self.bn2(self.fc2(x)))
        return module_input * x


class Depth_Wise_SE(Module):
    def __init__(
        self,
        c1,
        c2,
        c3,
        residual=False,
        kernel=(3, 3),
        stride=(2, 2),
        padding=(1, 1),
        groups=1,
        se_reduct=8,
    ):
        super().__init__()
        c1_in, c1_out = c1
        c2_in, c2_out = c2
        c3_in, c3_out = c3
        self.conv = Conv_block(c1_in, out_c=c1_out, kernel=(1, 1), padding=(0, 0), stride=(1, 1))
        self.conv_dw = Conv_block(c2_in, c2_out, groups=c2_in, kernel=kernel, padding=padding, stride=stride)
        self.project = Linear_block(c3_in, c3_out, kernel=(1, 1), padding=(0, 0), stride=(1, 1))
        self.residual = residual
        self.se_module = SEModule(c3_out, se_reduct)

    def forward(self, x):
        short_cut = x
        x = self.project(self.conv_dw(self.conv(x)))
        if self.residual:
            return short_cut + self.se_module(x)
        return x


class ResidualSE(Module):
    def __init__(self, c1, c2, c3, num_block, groups, kernel=(3, 3), stride=(1, 1), padding=(1, 1), se_reduct=4):
        super().__init__()
        modules = []
        for i in range(num_block):
            block = Depth_Wise_SE if i == num_block - 1 else Depth_Wise
            extra = {"se_reduct": se_reduct} if block is Depth_Wise_SE else {}
            modules.append(
                block(
                    c1[i],
                    c2[i],
                    c3[i],
                    residual=True,
                    kernel=kernel,
                    padding=padding,
                    stride=stride,
                    groups=groups,
                    **extra,
                )
            )
        self.model = Sequential(*modules)

    def forward(self, x):
        return self.model(x)


def _blocks(keep, first, count):
    """The (in, out) channel pairs of `count` residual blocks starting at keep[first]."""
    c1 = [(keep[first + 3 * i], keep[first + 3 * i + 1]) for i in range(count)]
    c2 = [(keep[first + 3 * i + 1], keep[first + 3 * i + 2]) for i in range(count)]
    c3 = [(keep[first + 3 * i + 2], keep[first + 3 * i + 3]) for i in range(count)]
    return c1, c2, c3


class MiniFASNet(Module):
    def __init__(self, keep, embedding_size, conv6_kernel=(7, 7), drop_p=0.0, num_classes=3, img_channel=3):
        super().__init__()
        self.embedding_size = embedding_size
        self.conv1 = Conv_block(img_channel, keep[0], kernel=(3, 3), stride=(2, 2), padding=(1, 1))
        self.conv2_dw = Conv_block(keep[0], keep[1], kernel=(3, 3), stride=(1, 1), padding=(1, 1), groups=keep[1])
        self.conv_23 = Depth_Wise(
            (keep[1], keep[2]),
            (keep[2], keep[3]),
            (keep[3], keep[4]),
            kernel=(3, 3),
            stride=(2, 2),
            padding=(1, 1),
            groups=keep[3],
        )
        self.conv_3 = Residual(*_blocks(keep, 4, 4), num_block=4, groups=keep[4])
        self.conv_34 = Depth_Wise(
            (keep[16], keep[17]),
            (keep[17], keep[18]),
            (keep[18], keep[19]),
            kernel=(3, 3),
            stride=(2, 2),
            padding=(1, 1),
            groups=keep[19],
        )
        self.conv_4 = Residual(*_blocks(keep, 19, 6), num_block=6, groups=keep[19])
        self.conv_45 = Depth_Wise(
            (keep[37], keep[38]),
            (keep[38], keep[39]),
            (keep[39], keep[40]),
            kernel=(3, 3),
            stride=(2, 2),
            padding=(1, 1),
            groups=keep[40],
        )
        self.conv_5 = Residual(*_blocks(keep, 40, 2), num_block=2, groups=keep[40])
        self.conv_6_sep = Conv_block(keep[46], keep[47], kernel=(1, 1), stride=(1, 1), padding=(0, 0))
        self.conv_6_dw = Linear_block(
            keep[47],
            keep[48],
            groups=keep[48],
            kernel=conv6_kernel,
            stride=(1, 1),
            padding=(0, 0),
        )
        self.conv_6_flatten = Flatten()
        self.linear = Linear(512, embedding_size, bias=False)
        self.bn = BatchNorm1d(embedding_size)
        self.drop = torch.nn.Dropout(p=drop_p)
        self.prob = Linear(embedding_size, num_classes, bias=False)

    def forward(self, x):
        out = self.conv1(x)
        out = self.conv2_dw(out)
        out = self.conv_23(out)
        out = self.conv_3(out)
        out = self.conv_34(out)
        out = self.conv_4(out)
        out = self.conv_45(out)
        out = self.conv_5(out)
        out = self.conv_6_sep(out)
        out = self.conv_6_dw(out)
        out = self.conv_6_flatten(out)
        if self.embedding_size != 512:
            out = self.linear(out)
        out = self.bn(out)
        out = self.drop(out)
        return self.prob(out)


class MiniFASNetSE(MiniFASNet):
    def __init__(self, keep, embedding_size, conv6_kernel=(7, 7), drop_p=0.75, num_classes=4, img_channel=3):
        super().__init__(
            keep=keep,
            embedding_size=embedding_size,
            conv6_kernel=conv6_kernel,
            drop_p=drop_p,
            num_classes=num_classes,
            img_channel=img_channel,
        )
        self.conv_3 = ResidualSE(*_blocks(keep, 4, 4), num_block=4, groups=keep[4])
        self.conv_4 = ResidualSE(*_blocks(keep, 19, 6), num_block=6, groups=keep[19])
        self.conv_5 = ResidualSE(*_blocks(keep, 40, 2), num_block=2, groups=keep[40])


KEEP = {
    "1.8M": [
        32, 32, 103, 103, 64, 13, 13, 64, 26, 26,
        64, 13, 13, 64, 52, 52, 64, 231, 231, 128,
        154, 154, 128, 52, 52, 128, 26, 26, 128, 52,
        52, 128, 26, 26, 128, 26, 26, 128, 308, 308,
        128, 26, 26, 128, 26, 26, 128, 512, 512,
    ],
    "1.8M_": [
        32, 32, 103, 103, 64, 13, 13, 64, 13, 13, 64, 13,
        13, 64, 13, 13, 64, 231, 231, 128, 231, 231, 128, 52,
        52, 128, 26, 26, 128, 77, 77, 128, 26, 26, 128, 26, 26,
        128, 308, 308, 128, 26, 26, 128, 26, 26, 128, 512, 512,
    ],
}


def mini_fas_net_v2(conv6_kernel):
    return MiniFASNet(KEEP["1.8M_"], 128, conv6_kernel, 0.2, 3, 3)


def mini_fas_net_v1_se(conv6_kernel):
    return MiniFASNetSE(KEEP["1.8M"], 128, conv6_kernel, 0.75, 3, 3)


ARCHITECTURES = {
    "MiniFASNetV2": mini_fas_net_v2,
    "MiniFASNetV1SE": mini_fas_net_v1_se,
}
